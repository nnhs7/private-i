<script>
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { onMount } from 'svelte';

  const PALETTE = ['#6aa9d8', '#7cc4a0', '#c99ad6', '#e0937e', '#d6c46c', '#8f9fe8', '#d88fb2', '#86c9c2'];
  const OTHER = '#5d7186';

  const gb = (b) => (b >= 2 ** 30 ? `${(b / 2 ** 30).toFixed(1)}GB` : `${Math.max(1, Math.round(b / 2 ** 20))}MB`);
  const pad = (n) => String(n).padStart(2, '0');
  const toInput = (d) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
  const hm = (ms) => { const d = new Date(ms); return `${pad(d.getHours())}:${pad(d.getMinutes())}`; };
  const appName = (p) => p.replace(/\.exe$/i, '');
  function dur(ms) {
    const m = Math.round(ms / 60000);
    if (m < 1) return `${Math.round(ms / 1000)}초`;
    const h = Math.floor(m / 60);
    return h ? `${h}시간 ${m % 60}분` : `${m}분`;
  }
  let dayStart = $state(0);
  function bounds(value) {
    const [y, m, d] = value.split('-').map(Number);
    return [new Date(y, m - 1, d, dayStart).getTime(), new Date(y, m - 1, d + 1, dayStart).getTime()];
  }
  const logicalToday = (t) => toInput(new Date(t - dayStart * 3600e3));
  const TOPIC_STATE = {
    today: '하루가 끝나면 이날 한 일을 주제별로 정리해요. 지금 정리를 누르면 바로 정리해요.',
    waiting: '정리 대기 중이에요. 2분쯤 자리를 비우거나 지금 정리를 누르면 시작해요.',
    running: '주제를 정리하고 있어요.',
    no_model: '주제 정리에 쓸 AI 모델이 없어요. 설정에서 받을 수 있어요.',
    failed: '이날은 주제를 정리하지 못했어요. 지금 정리를 눌러 다시 시도할 수 있어요.',
  };

  let date = $state(toInput(new Date()));
  let day = $state(null);
  let topics = $state(null);
  let icons = $state({ apps: {}, sites: {} });
  let mode = $state(localStorage.getItem('view') === 'list' ? 'list' : 'schedule');
  $effect(() => localStorage.setItem('view', mode));
  let error = $state('');
  let settings = $state(null);
  let models = $state(null);
  let consent = $state(null);
  let update = $state(null);
  let editing = $state(null);
  let draft = $state('');
  let now = $state(Date.now());
  let dialog;

  const isToday = $derived(date === logicalToday(now));
  const heading = $derived(
    new Intl.DateTimeFormat('ko-KR', { month: 'long', day: 'numeric', weekday: 'long' }).format(new Date(bounds(date)[0]))
  );
  const colors = $derived(new Map((day?.apps ?? []).map((a, i) => [a.name, PALETTE[i] ?? OTHER])));

  const range = $derived.by(() => {
    const [s, e] = bounds(date);
    const segs = day?.segments ?? [];
    if (!segs.length) return [s + 9 * 3600e3, s + 18 * 3600e3];
    const hour = 3600e3;
    const first = Math.floor((segs[0].start_ms - s) / hour) * hour + s;
    let last = Math.max(...segs.map((x) => x.end_ms));
    if (isToday) last = Math.max(last, now);
    return [first, Math.min(e, Math.ceil((last - s) / hour) * hour + s)];
  });
  const hours = $derived.by(() => {
    const out = [];
    for (let t = range[0]; t <= range[1]; t += 3600e3) out.push(t);
    return out;
  });
  const HOUR_PX = 96;
  const MIN_BLOCK_PX = 44;
  const MIN_BLOCK_MS = 2 * 60_000;
  const MERGE_GAP = 10 * 60_000;

  const SITES = [
    ['youtube.com', '#ff0033', '#fff', '▶'], ['netflix.com', '#e50914', '#fff', 'N'], ['twitch.tv', '#9146ff', '#fff', 'T'],
    ['chzzk.naver.com', '#00ffa3', '#0c2a1f', '치'], ['naver.com', '#03c75a', '#fff', 'N'], ['google.com', '#fff', '#4285f4', 'G'],
    ['github.com', '#e6ecf2', '#24292f', 'G'], ['namu.wiki', '#00a495', '#fff', '나'], ['tving.com', '#ff153c', '#fff', 'T'],
    ['laftel.net', '#816bff', '#fff', 'L'], ['disneyplus.com', '#0e3d8c', '#fff', 'D'], ['primevideo.com', '#1a98ff', '#fff', 'P'],
  ];
  const siteOf = (domain) => domain && SITES.find(([d]) => domain === d || domain.endsWith('.' + d));
  const hasSite = (domain) => domain && (icons.sites[domain] || siteOf(domain));
  const iconOf = (process, domain) => {
    const site = siteOf(domain);
    if (domain && icons.sites[domain]) return { src: icons.sites[domain], label: domain, c: site?.[1] ?? colors.get(process) ?? OTHER };
    if (site) return { bg: site[1], fg: site[2], glyph: site[3], label: site[0], c: site[1] };
    if (process && icons.apps[process]) return { src: icons.apps[process], label: appName(process), c: colors.get(process) ?? OTHER };
    const name = process ? appName(process) : domain ?? '?';
    return { bg: process ? colors.get(process) ?? OTHER : OTHER, fg: '#16222e', glyph: name[0].toUpperCase(), label: name, c: process ? colors.get(process) ?? OTHER : OTHER };
  };
  function dominant(spans) {
    const by = new Map();
    for (const seg of day?.segments ?? []) {
      if (seg.is_away) continue;
      for (const [a, b] of spans) {
        const o = Math.min(b, seg.end_ms) - Math.max(a, seg.start_ms);
        if (o <= 0) continue;
        const k = hasSite(seg.domain) ? `${seg.process}|${seg.domain}` : `${seg.process}|`;
        by.set(k, (by.get(k) ?? 0) + o);
      }
    }
    const best = [...by].sort((x, y) => y[1] - x[1])[0];
    if (!best) return iconOf(null, null);
    const [p, d] = best[0].split('|');
    return iconOf(p, d || null);
  }
  const topicList = $derived(
    topics?.topics?.length ? topics.topics.map((t) => ({ ...t, icon: dominant(t.spans), other: t.name === '기타' })) : []
  );
  const blocks = $derived.by(() => {
    const raw = topicList.length
      ? topicList.flatMap((t) => t.spans.map(([a, b]) => ({ name: t.name, icon: t.icon, other: t.other, a, b })))
      : (day?.segments ?? []).filter((seg) => !seg.is_away).map((seg) => ({ name: appName(seg.process), icon: iconOf(seg.process, null), a: seg.start_ms, b: seg.end_ms }));
    const out = [];
    for (const blk of raw.sort((x, y) => x.a - y.a)) {
      const last = out.at(-1);
      if (last && last.name === blk.name && blk.a - last.b < MERGE_GAP) last.b = Math.max(last.b, blk.b);
      else out.push({ ...blk });
    }
    return out;
  });
  const scheduled = $derived.by(() => {
    const out = [];
    for (const blk of blocks) {
      const a = Math.max(blk.a, out.at(-1)?.b ?? range[0]);
      const b = Math.min(blk.b, range[1]);
      if (b - a >= MIN_BLOCK_MS) out.push({ ...blk, a, b });
    }
    return out;
  });
  const marks = $derived.by(() => {
    const out = [{ t: range[0], y: 0 }];
    const to = (t, h) => out.push({ t, y: out.at(-1).y + h });
    for (const { a, b } of scheduled) {
      if (a > out.at(-1).t) to(a, ((a - out.at(-1).t) / 3600e3) * HOUR_PX);
      to(b, Math.max(MIN_BLOCK_PX, ((b - a) / 3600e3) * HOUR_PX));
    }
    if (range[1] > out.at(-1).t) to(range[1], ((range[1] - out.at(-1).t) / 3600e3) * HOUR_PX);
    return out;
  });
  const y = (t) => {
    let i = 1;
    while (i < marks.length - 1 && marks[i].t < t) i++;
    const p = marks[i - 1], q = marks[i] ?? p;
    if (q.t === p.t) return p.y;
    return p.y + ((Math.min(Math.max(t, p.t), q.t) - p.t) / (q.t - p.t)) * (q.y - p.y);
  };
  const spanText = (spans) =>
    spans.slice(0, 4).map(([a, b]) => `${hm(a)}–${hm(b)}`).join(', ') + (spans.length > 4 ? ` 외 ${spans.length - 4}번` : '');
  const dataUrls = (m) => Object.fromEntries(Object.entries(m).map(([k, v]) => [k, `data:image/png;base64,${btoa(String.fromCharCode(...v))}`]));
  const loadIcons = () =>
    invoke('get_icons').then((m) => {
      icons = { apps: dataUrls(m.apps), sites: dataUrls(m.sites) };
    });

  async function load(value) {
    const [startMs, endMs] = bounds(value);
    try {
      [day, topics] = await Promise.all([invoke('get_day', { startMs, endMs }), invoke('get_topics', { day: value })]);
      error = '';
    } catch (e) {
      error = `기록을 읽지 못했어요: ${e}`;
    }
  }
  $effect(() => { load(date); });

  function shift(days) {
    const [y, m, d] = date.split('-').map(Number);
    date = toInput(new Date(y, m - 1, d + days));
  }

  async function openSettings() {
    [settings, models, update] = await Promise.all([invoke('get_settings'), invoke('get_models'), invoke('get_update')]);
    consent = null;
    dialog.showModal();
  }
  function startRename(t) {
    editing = t.name;
    draft = t.name;
  }
  async function finishRename(save) {
    const from = editing;
    editing = null;
    if (!save || !draft.trim() || draft.trim() === from) return;
    try {
      await invoke('rename_topic', { from, to: draft.trim() });
      load(date);
    } catch (err) {
      error = `이름을 바꾸지 못했어요: ${err}`;
    }
  }
  async function runTopics() {
    try {
      await invoke('run_topics', { day: date });
      topics = await invoke('get_topics', { day: date });
    } catch (err) {
      error = `주제 정리를 시작하지 못했어요: ${err}`;
    }
  }
  async function refreshUpdate() {
    if (dialog?.open) update = await invoke('get_update');
  }
  async function refreshModels() {
    if (dialog?.open) models = await invoke('get_models');
  }
  async function download(m) {
    consent = null;
    try {
      await invoke('download_model', { id: m.id });
    } catch (err) {
      error = `모델을 받지 못했어요: ${err}`;
    }
    refreshModels();
  }
  async function saveSettings(e) {
    e.preventDefault();
    try {
      await invoke('save_settings', { settings });
      await invoke('select_model', { id: models.selected });
      dialog.close();
      dayStart = settings.day_start_hour;
      load(date);
    } catch (err) {
      error = `설정을 저장하지 못했어요: ${err}`;
    }
  }

  onMount(() => {
    invoke('get_settings').then((s) => {
      dayStart = s.day_start_hour;
      date = logicalToday(Date.now());
    });
    loadIcons();
    const unTopics = listen('topics', () => { load(date); loadIcons(); });
    const unProgress = listen('topics-progress', () => invoke('get_topics', { day: date }).then((t) => (topics = t)));
    const unIcons = listen('icons', loadIcons);
    const unModels = listen('models', refreshModels);
    const unUpdate = listen('update', refreshUpdate);
    const timer = setInterval(() => {
      now = Date.now();
      if (isToday) { load(date); loadIcons(); }
    }, 60_000);
    const unlisten = listen('open-today', () => { date = logicalToday(Date.now()); });
    return () => { clearInterval(timer); unlisten.then((f) => f()); unTopics.then((f) => f()); unProgress.then((f) => f()); unIcons.then((f) => f()); unModels.then((f) => f()); unUpdate.then((f) => f()); };
  });
</script>

<main>
  <header>
    <div class="nav">
      <button onclick={() => shift(-1)} aria-label="전날">‹</button>
      <h1>{heading}</h1>
      <button onclick={() => shift(1)} aria-label="다음 날" disabled={isToday}>›</button>
    </div>
    <div class="tools">
      <input type="date" bind:value={() => date, (v) => { if (v) date = v; }} aria-label="날짜 고르기" />
      {#if !isToday}<button onclick={() => (date = logicalToday(Date.now()))}>오늘</button>{/if}
      <button onclick={openSettings}>설정</button>
    </div>
  </header>

  {#if error}<p class="error">{error}</p>{/if}

  {#snippet badge(i)}
    {#if i.src}<img class="icon" src={i.src} alt="" />{:else}<span class="icon" style:background={i.bg} style:color={i.fg} aria-hidden="true">{i.glyph}</span>{/if}
  {/snippet}

  {#if day}
    <p class="totals">
      컴퓨터 앞에서 <strong>{dur(day.active_ms)}</strong>
      {#if day.away_ms > 0}<span class="muted">, 자리 비움 {dur(day.away_ms)}</span>{/if}
    </p>

    {#if day.segments.length === 0}
      <p class="empty">이날은 기록이 없어요. Private I가 켜져 있는 동안 맨 앞에 띄운 창만 기록돼요.</p>
    {:else}
      <div class="board">
        <section class="main-col">
          <div class="section-head">
            <h2>{topicList.length ? '주제' : '활동'}</h2>
            <div class="head-tools">
            {#if topics && topics.state !== 'no_model'}
              <button class="run" disabled={topics.state === 'running'} onclick={runTopics}>{topicList.length ? '다시 정리' : '지금 정리'}</button>
            {/if}
            <div class="switch" role="group" aria-label="보기 방식">
              <button class={{ on: mode === 'schedule' }} aria-pressed={mode === 'schedule'} onclick={() => (mode = 'schedule')}>시간표</button>
              <button class={{ on: mode === 'list' }} aria-pressed={mode === 'list'} onclick={() => (mode = 'list')}>목록</button>
            </div>
            </div>
          </div>
          {#if topics?.state === 'running'}
            {const [done, total] = $derived(topics.progress ?? [0, 0])}
            <div class="progress" role="status">
              <progress max={total || 1} value={done} aria-label="주제 정리 진행률"></progress>
              <span class="muted">{total ? `주제를 정리하고 있어요 (${done}/${total}줄)` : 'AI 모델을 불러오고 있어요'}</span>
            </div>
          {:else if topics && topics.state !== 'done'}
            <p class="muted note">{TOPIC_STATE[topics.state]}{#if mode === 'schedule'} 그전까지는 앱 기준으로 보여 줘요.{/if}</p>
          {:else if topics?.state === 'done' && !topicList.length}
            <p class="muted note">정리할 활동이 없었어요.</p>
          {/if}

          {#if mode === 'schedule'}
            <div class="schedule" style:height="{y(range[1])}px">
              {#each hours as h}
                <span class="hour" style:top="{y(h)}px"><span>{new Date(h).getHours()}시</span></span>
              {/each}
              <div class="lane">
                {#each scheduled as b}
                  <button
                    type="button"
                    class={['block', { other: b.other }]}
                    style:top="{y(b.a)}px"
                    style:height="{y(b.b) - y(b.a) - 2}px"
                    style:--c={b.other ? OTHER : b.icon.c}
                    aria-label="{b.name}, {hm(b.a)}부터 {hm(b.b)}까지"
                  >
                    {@render badge(b.icon)}
                    <span class="name">{b.name}</span>
                    <span class="tip"><strong>{b.name}</strong><span>{hm(b.a)}–{hm(b.b)}, {dur(b.b - b.a)}</span></span>
                  </button>
                {/each}
                {#if isToday && now < range[1]}<span class="now" style:top="{y(now)}px" title="지금"></span>{/if}
              </div>
            </div>
          {:else if topicList.length}
            <ol class="topic-list">
              {#each topicList as t}
                <li class={{ other: t.other }}>
                  {@render badge(t.icon)}
                  {#if editing === t.name}
                    <input
                      class="rename"
                      bind:value={draft}
                      aria-label="새 주제 이름"
                      {@attach (el) => el.select()}
                      onkeydown={(e) => { if (e.key === 'Enter') finishRename(true); if (e.key === 'Escape') finishRename(false); }}
                      onblur={() => finishRename(true)}
                    />
                  {:else}
                    <span class="name">{t.name}</span>
                  {/if}
                  <span class="time">{dur(t.ms)}</span>
                  <span class="spans">{spanText(t.spans)}{#if !t.other && editing !== t.name}<button class="edit" onclick={() => startRename(t)}>이름 바꾸기</button>{/if}</span>
                  <span class="detail">{t.detail}</span>
                </li>
              {/each}
            </ol>
          {:else}
            <ol class="topic-list">
              {#each blocks as b}
                <li>
                  {@render badge(b.icon)}
                  <span class="name">{b.name}</span>
                  <span class="time">{dur(b.b - b.a)}</span>
                  <span class="spans">{hm(b.a)}–{hm(b.b)}</span>
                </li>
              {/each}
            </ol>
          {/if}
        </section>

        <aside class="side-col">
          <section>
            <h2>앱별</h2>
            <ol class="bars">
              {#each day.apps as a}
                <li>
                  {@render badge(iconOf(a.name, null))}
                  <span class="name">{appName(a.name)}</span>
                  <span class="time">{dur(a.ms)}</span>
                  <span class="bar" style:width="{(a.ms / day.apps[0].ms) * 100}%" style:background={colors.get(a.name)}></span>
                </li>
              {/each}
            </ol>
          </section>
          <section>
            <h2>사이트별</h2>
            {#if day.domains.length}
              <ol class="bars">
                {#each day.domains as d}
                  <li>
                    {@render badge(iconOf(null, d.name))}
                    <span class="name">{d.name}</span>
                    <span class="time">{dur(d.ms)}</span>
                    <span class="bar" style:width="{(d.ms / day.domains[0].ms) * 100}%"></span>
                  </li>
                {/each}
              </ol>
            {:else}
              <p class="muted">브라우저 주소를 읽은 기록이 없어요.</p>
            {/if}
          </section>
        </aside>
      </div>
    {/if}
  {/if}
</main>

<dialog bind:this={dialog}>
  {#if settings}
    <form onsubmit={saveSettings}>
      <h2>설정</h2>
      <label>
        입력이 없으면 자리 비움으로 볼 시간
        <span><input type="number" min="1" max="240" bind:value={settings.away_minutes} required /> 분</span>
      </label>
      <label>
        타임라인에서 앞 활동에 합칠 짧은 전환
        <span><input type="number" min="0" max="600" bind:value={settings.merge_seconds} required /> 초 미만</span>
      </label>
      <label>
        하루가 바뀌는 시각
        <span>
          <select bind:value={settings.day_start_hour}>
            {#each [0, 1, 2, 3, 4, 5, 6] as h}<option value={h}>{h === 0 ? '자정' : `새벽 ${h}시`}</option>{/each}
          </select>
        </span>
      </label>
      <label class="check">
        <input type="checkbox" bind:checked={settings.autostart} /> Windows 시작 시 자동 실행
      </label>
      <p class="muted">영상을 보거나 전체 화면 앱을 쓰는 동안에는 입력이 없어도 자리 비움으로 보지 않아요.</p>

      <fieldset class="models">
        <legend>주제 정리 AI 모델</legend>
        <p class="muted">이 PC의 메모리는 {gb(models.ram)}예요. 하루가 끝난 뒤 자리를 비웠을 때 이 컴퓨터 안에서만 돌아가요.</p>
        {#each models.models as m}
          {const dl = $derived(models.download?.id === m.id ? models.download : null)}
          <div class="model">
            <label class="check">
              <input type="radio" name="model" value={m.id} bind:group={models.selected} />
              <span><strong>{m.name}</strong> {gb(m.size)}{#if m.recommended}<span class="tag">이 PC에 추천</span>{/if}</span>
            </label>
            <p class="muted">{m.note}</p>
            {#if dl && !dl.error}
              <progress max={dl.size} value={dl.done}></progress>
              <span class="row"><span class="muted">{gb(dl.done)} / {gb(dl.size)} 받는 중</span><button type="button" onclick={() => invoke('cancel_download')}>취소</button></span>
            {:else if consent === m}
              <div class="consent">
                <p>{m.name} 모델 파일({gb(m.size)})을 huggingface.co에서 받아요. Private I가 인터넷에 연결하는 건 이 다운로드뿐이고, 내 기록은 어디에도 보내지 않아요. 받은 파일은 SHA-256 값으로 확인해요.</p>
                <span class="row"><button type="button" onclick={() => (consent = null)}>취소</button><button type="button" class="primary" onclick={() => download(m)}>받기</button></span>
              </div>
            {:else if m.installed}
              <span class="muted">설치됨</span>
            {:else}
              {#if dl?.error}<p class="error">받지 못했어요: {dl.error}</p>{/if}
              <button type="button" disabled={models.download && !models.download.error} onclick={() => (consent = m)}>{dl?.error ? '이어 받기' : '받기'}</button>
            {/if}
          </div>
        {/each}
        <p class="muted">직접 받은 .gguf 파일은 <code>{models.dir}</code> 폴더에 넣으면 돼요.</p>
      </fieldset>

      {#if update}
        {const u = $derived(update.status)}
        <div class="update">
          <span>Private I {update.version}</span>
          {#if u.state === 'checking'}
            <span class="muted">확인하는 중…</span>
          {:else if u.state === 'latest'}
            <span class="row"><span class="muted">최신 버전이에요.</span><button type="button" onclick={() => invoke('check_update')}>다시 확인</button></span>
          {:else if u.state === 'available'}
            <button type="button" class="primary" onclick={() => invoke('install_update')}>{u.version}로 업데이트 ({gb(u.size)})</button>
          {:else if u.state === 'downloading'}
            <progress max={u.size} value={u.done}></progress>
          {:else if u.state === 'installing'}
            <span class="muted">설치 프로그램을 실행해요. 앱이 잠시 꺼졌다 켜져요.</span>
          {:else}
            <button type="button" onclick={() => invoke('check_update')}>업데이트 확인</button>
          {/if}
        </div>
        {#if u.state === 'failed'}<p class="error small">업데이트를 확인하거나 받지 못했어요: {u.error}</p>{/if}
        {#if u.state === 'idle' || u.state === 'failed'}<p class="muted small">누르면 GitHub에서 최신 버전 정보만 받아 와요. 내 기록은 보내지 않아요.</p>{/if}
      {/if}
      <div class="actions">
        <button type="button" onclick={() => dialog.close()}>취소</button>
        <button type="submit" class="primary">저장</button>
      </div>
    </form>
  {/if}
</dialog>

<style>
  main { max-width: 1040px; margin: 0 auto; padding: 1.5rem 2rem 3rem; }
  header { display: flex; justify-content: space-between; align-items: center; gap: 1rem; flex-wrap: wrap; }
  .nav { display: flex; align-items: center; gap: 0.75rem; }
  .nav button { font-size: 1.25rem; line-height: 1; padding: 0.2rem 0.6rem; }
  .nav button:disabled { opacity: 0.3; cursor: default; }
  h1 { font-size: 1.6rem; font-weight: 600; margin: 0; letter-spacing: -0.01em; }
  h2 { font-size: 1rem; font-weight: 600; margin: 2rem 0 0.75rem; }
  .tools { display: flex; gap: 0.5rem; }
  .muted { color: var(--muted); }
  .error { color: #f0a0a0; }
  .totals { margin: 1.25rem 0 0.75rem; font-size: 1.1rem; }
  .totals strong { font-weight: 600; }
  .empty { color: var(--muted); margin-top: 2rem; }

  .board { display: grid; grid-template-columns: minmax(0, 1.6fr) minmax(0, 1fr); gap: 2.5rem; align-items: start; }
  @media (max-width: 820px) { .board { grid-template-columns: 1fr; gap: 0; } }
  .side-col { position: sticky; top: 1rem; }
  .section-head { display: flex; justify-content: space-between; align-items: center; margin: 2rem 0 0.75rem; }
  .section-head h2 { margin: 0; }
  .switch { display: flex; border: 1px solid var(--line); border-radius: 6px; overflow: hidden; }
  .switch button { border: 0; border-radius: 0; background: none; padding: 0.2rem 0.75rem; font-size: 0.9rem; color: var(--muted); }
  .switch button.on { background: var(--night-2); color: var(--text); }
  .note { margin: 0 0 0.75rem; font-size: 0.9rem; }
  .head-tools { display: flex; align-items: center; gap: 0.5rem; }
  .run { font-size: 0.9rem; padding: 0.2rem 0.75rem; }
  .run:disabled { opacity: 0.5; cursor: default; }
  .progress { display: flex; flex-direction: column; gap: 0.3rem; margin: 0 0 0.9rem; font-size: 0.9rem; }
  .progress progress { width: 100%; height: 6px; accent-color: var(--amber); }

  .icon {
    width: 20px; height: 20px; border-radius: 5px; flex: none; display: inline-grid; place-items: center;
    font-size: 0.7rem; font-weight: 700; line-height: 1; object-fit: contain;
  }

  .schedule { position: relative; margin-left: 2.75rem; }
  .hour { position: absolute; left: -2.75rem; right: 0; border-top: 1px solid var(--line); }
  .hour span { position: absolute; top: -0.6rem; left: 0; width: 2.3rem; text-align: right; font-size: 0.75rem; color: var(--muted); background: var(--night); }
  .lane { position: absolute; left: 8px; right: 0; top: 0; bottom: 0; }
  .block {
    position: absolute; left: 0; right: 0; display: flex; align-items: center; justify-content: center; gap: 0.5rem; padding: 0 0.75rem;
    background: color-mix(in srgb, var(--c) 42%, var(--night-2));
    border: 0; border-left: 4px solid var(--c); border-radius: 3px 10px 10px 3px;
    overflow: visible; cursor: default; text-align: left; outline-offset: 1px;
  }
  .block:hover, .block:focus-visible { z-index: 2; border-color: var(--c); background: color-mix(in srgb, var(--c) 58%, var(--night-2)); }
  .block .icon { width: 28px; height: 28px; border-radius: 22%; font-size: 0.85rem; }
  .block .name { min-width: 0; font-size: 0.9rem; font-weight: 500; color: var(--text); }
  .tip {
    display: none; position: absolute; left: 12px; bottom: calc(100% + 6px); z-index: 3; pointer-events: none;
    flex-direction: column; gap: 0.1rem; min-width: 12rem; max-width: 22rem; padding: 0.5rem 0.75rem;
    background: var(--night); border: 1px solid var(--line); border-radius: 8px; box-shadow: 0 6px 18px rgba(0, 0, 0, 0.35);
    font-size: 0.9rem;
  }
  .tip strong { font-weight: 600; }
  .tip span { color: var(--muted); font-size: 0.82rem; }
  .block:hover .tip, .block:focus-visible .tip { display: flex; }
  .now { position: absolute; left: -8px; right: 0; height: 2px; background: var(--amber); }

  ol { list-style: none; margin: 0; padding: 0; }
  .topic-list li {
    display: grid; grid-template-columns: auto 1fr auto; column-gap: 0.6rem; align-items: center;
    padding: 0.55rem 0; border-bottom: 1px solid var(--line);
  }
  .topic-list li.other { opacity: 0.7; }
  .topic-list .rename { min-width: 0; padding: 0.15rem 0.4rem; background: var(--night); border: 1px solid var(--amber); border-radius: 4px; }
  .topic-list .edit { margin-left: 0.6rem; padding: 0.05rem 0.5rem; font-size: 0.78rem; color: var(--muted); opacity: 0; }
  .topic-list li:hover .edit, .topic-list .edit:focus-visible { opacity: 1; }
  .topic-list .spans, .topic-list .detail { grid-column: 2 / -1; color: var(--muted); font-size: 0.82rem; }
  .bars li {
    display: grid; grid-template-columns: auto 1fr auto; align-items: center;
    column-gap: 0.5rem; padding: 0.3rem 0;
  }
  .bars .bar { grid-column: 1 / -1; height: 3px; border-radius: 2px; background: var(--muted); opacity: 0.8; margin-top: 0.2rem; }
  .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .time { color: var(--muted); font-size: 0.9rem; }

  dialog {
    background: var(--night-2); color: var(--text); border: 1px solid var(--line);
    border-radius: 10px; padding: 1.5rem; width: min(520px, 90vw); max-height: 90vh;
  }
  dialog::backdrop { background: rgba(10, 16, 24, 0.6); }
  dialog h2 { margin-top: 0; }
  form label { display: flex; flex-direction: column; gap: 0.3rem; margin-bottom: 1rem; }
  form label input[type='number'] { width: 5rem; }
  form label.check { flex-direction: row; align-items: center; gap: 0.5rem; }
  .actions { display: flex; justify-content: flex-end; gap: 0.5rem; margin-top: 1rem; }
  .models { border: 1px solid var(--line); border-radius: 8px; padding: 0.75rem 1rem; margin: 1rem 0 0; }
  .models legend { padding: 0 0.3rem; font-weight: 600; }
  .models .model { padding: 0.5rem 0; border-top: 1px solid var(--line); }
  .models .model label { margin-bottom: 0.2rem; }
  .models .model p { margin: 0 0 0.4rem; font-size: 0.85rem; }
  .models .tag { margin-left: 0.5rem; font-size: 0.75rem; color: var(--amber); }
  .models progress { width: 100%; accent-color: var(--amber); }
  .models .row { display: flex; justify-content: space-between; align-items: center; gap: 0.5rem; }
  .models .consent { background: var(--night); border-radius: 6px; padding: 0.6rem 0.75rem; }
  .models .consent .row { justify-content: flex-end; }
  .models code { word-break: break-all; }
  .update { display: flex; justify-content: space-between; align-items: center; gap: 0.75rem; margin-top: 1rem; }
  .update .row { display: flex; align-items: center; gap: 0.75rem; }
  .update progress { flex: 1; accent-color: var(--amber); }
  .small { font-size: 0.82rem; margin: 0.3rem 0 0; }
  .primary { background: var(--amber); color: var(--night); border-color: var(--amber); font-weight: 600; }
</style>
