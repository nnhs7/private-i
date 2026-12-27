<script>
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { onMount } from 'svelte';
  import Room from './Room.svelte';
  import { schedule } from './schedule.js';
  import { appName, dur, status } from './status.js';
  import { THEMES, applyTheme, savedTheme } from './themes.js';

  const PALETTE = ['#8f86ff', '#4fc1a6', '#ff6b78', '#f2b13e', '#58b1f0', '#d88fe0', '#9ccf5a', '#ff9a6b'];
  const OTHER = '#7d86a8';

  const gb = (b) => (b >= 2 ** 30 ? `${(b / 2 ** 30).toFixed(1)}GB` : `${Math.max(1, Math.round(b / 2 ** 20))}MB`);
  const pad = (n) => String(n).padStart(2, '0');
  const toInput = (d) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
  const hm = (ms) => { const d = new Date(ms); return `${pad(d.getHours())}:${pad(d.getMinutes())}`; };
  const hourText = (ms) => `${new Date(ms).getHours()}시`;
  let dayStart = $state(0);
  function bounds(value) {
    const [y, m, d] = value.split('-').map(Number);
    return [new Date(y, m - 1, d, dayStart).getTime(), new Date(y, m - 1, d + 1, dayStart).getTime()];
  }
  const logicalToday = (t) => toInput(new Date(t - dayStart * 3600e3));
  const TOPIC_STATE = {
    today: '하루가 끝나면 이날 한 일을 주제별로 정리해요. 지금 정리를 누르면 바로 정리해요.',
    waiting: '정리 대기 중이에요. 2분쯤 자리를 비우거나 지금 정리를 누르면 시작해요.',
    no_model: '주제 정리에 쓸 AI 모델이 없어요. 설정에서 받을 수 있어요.',
    failed: '이날은 주제를 정리하지 못했어요. 지금 정리를 눌러 다시 시도할 수 있어요.',
  };

  let date = $state(toInput(new Date()));
  let day = $state(null);
  let topics = $state(null);
  let icons = $state({ apps: {}, sites: {} });
  let mode = $state(localStorage.getItem('view') === 'list' ? 'list' : 'schedule');
  $effect(() => localStorage.setItem('view', mode));
  let theme = $state(savedTheme());
  $effect.pre(() => applyTheme(theme));
  let paused = $state(false);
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

  const say = $derived(status({ isToday, now, paused, day, topics }));
  const MERGE_GAP = 10 * 60_000;
  const TOP = 8;
  let showAll = $state({ apps: false, sites: false });

  const SITES = [
    ['youtube.com', '#ff0033', '#fff', '▶'], ['netflix.com', '#e50914', '#fff', 'N'], ['twitch.tv', '#9146ff', '#fff', 'T'],
    ['chzzk.naver.com', '#00ffa3', '#0c2a1f', '치'], ['naver.com', '#03c75a', '#fff', 'N'], ['google.com', '#fff', '#4285f4', 'G', '#4285f4'],
    ['github.com', '#e6ecf2', '#24292f', 'G', '#8b949e'], ['namu.wiki', '#00a495', '#fff', '나'], ['tving.com', '#ff153c', '#fff', 'T'],
    ['laftel.net', '#816bff', '#fff', 'L'], ['disneyplus.com', '#0e3d8c', '#fff', 'D'], ['primevideo.com', '#1a98ff', '#fff', 'P'],
  ];
  const siteOf = (domain) => domain && SITES.find(([d]) => domain === d || domain.endsWith('.' + d));
  const hasSite = (domain) => domain && (icons.sites[domain] || siteOf(domain));
  const iconOf = (process, domain) => {
    const site = siteOf(domain);
    if (domain && icons.sites[domain]) return { src: icons.sites[domain], label: domain, c: site?.[4] ?? site?.[1] ?? colors.get(process) ?? OTHER };
    if (site) return { bg: site[1], fg: site[2], glyph: site[3], label: site[0], c: site[4] ?? site[1] };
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
  const scheduled = $derived(schedule(blocks, ...bounds(date), isToday ? now : null));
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

  function refreshToday() {
    now = Date.now();
    if (isToday) load(date);
  }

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
    invoke('is_paused').then((p) => (paused = p));
    const unPaused = listen('paused', (e) => { paused = e.payload; refreshToday(); });
    const unTopics = listen('topics', () => { load(date); loadIcons(); });
    const unProgress = listen('topics-progress', () => invoke('get_topics', { day: date }).then((t) => (topics = t)));
    const unIcons = listen('icons', loadIcons);
    const unModels = listen('models', refreshModels);
    const unUpdate = listen('update', refreshUpdate);
    const timer = setInterval(() => { refreshToday(); loadIcons(); }, 60_000);
    const unlisten = listen('open-today', () => { date = logicalToday(Date.now()); });
    return () => { clearInterval(timer); unPaused.then((f) => f()); unlisten.then((f) => f()); unTopics.then((f) => f()); unProgress.then((f) => f()); unIcons.then((f) => f()); unModels.then((f) => f()); unUpdate.then((f) => f()); };
  });
</script>

<svelte:window onfocus={refreshToday} />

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

  <Room state={say.state} text={say.text} {theme} />

  {#if error}<p class="error">{error}</p>{/if}

  {#snippet badge(i)}
    {#if i.src}<img class="icon" src={i.src} alt="" />{:else}<span class="icon" style:background={i.bg} style:color={i.fg} aria-hidden="true">{i.glyph}</span>{/if}
  {/snippet}

  {#if day}
    {#if day.segments.length}
      <p class="totals">
        컴퓨터 앞에서 <strong>{dur(day.active_ms)}</strong>{#if day.away_ms > 0}<span class="muted">, 자리 비움 {dur(day.away_ms)}</span>{/if}
      </p>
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
            <progress class="progress" max={total || 1} value={total ? done : undefined} aria-label="주제 정리 진행률"></progress>
          {:else if topics && topics.state !== 'done'}
            <p class="muted note">{TOPIC_STATE[topics.state]}{#if mode === 'schedule'}{' '}그전까지는 앱 기준으로 보여 줘요.{/if}</p>
          {:else if topics?.state === 'done' && !topicList.length}
            <p class="muted note">정리할 활동이 없었어요.</p>
          {/if}

          {#if mode === 'schedule'}
            <ol class="schedule" style:height="{scheduled.height}px">
              {#each scheduled.hours as h (h.t)}
                <li class="hour" style:top="{h.y}px" aria-hidden="true">
                  {#if scheduled.now === null || Math.abs(scheduled.now - h.y) > 18}<time>{hourText(h.t)}</time>{/if}
                </li>
              {/each}
              {#each scheduled.items as b (`${b.gap ? 'gap' : 'at'}${b.a}`)}
                {#if b.gap}
                  <li class="gap" style:top="{b.y}px">{hourText(b.a)} – {hourText(b.b)} 비어 있음</li>
                {:else}
                  <li class="slot" style:top="{b.y}px" style:height="{Math.max(3, b.h - 2)}px">
                    {#if b.items}
                      <button type="button" class="group" popovertarget="short-{b.a}" aria-label="짧게 한 일 {b.items.length}개, {hm(b.a)}부터 {hm(b.b)}까지">
                        {#if b.h >= 18}
                          <span class="group-head">
                            <span>짧게 한 일 {b.items.length}개</span>
                            {#if b.h < 60}{#each b.top.slice(0, 3) as t}{@render badge(t.icon)}{/each}{/if}
                            <span class="len">{dur(b.ms)}</span>
                          </span>
                        {/if}
                        {#if b.h >= 60}
                          <span class="chips">
                            {#each b.top.slice(0, 3) as t}
                              <span class="chip">{@render badge(t.icon)}<span class="name">{t.name}</span><span class="muted">{dur(t.ms)}</span></span>
                            {/each}
                            {#if b.top.length > 3}<span class="muted">외 {b.top.length - 3}개</span>{/if}
                          </span>
                        {/if}
                      </button>
                      <ol class="shorts" id="short-{b.a}" popover>
                        {#each b.items as i (i.a)}
                          <li><time>{hm(i.a)}</time>{@render badge(i.icon)}<span class="name">{i.name}</span><span class="len">{dur(i.ms)}</span></li>
                        {/each}
                      </ol>
                    {:else}
                      <button
                        type="button"
                        class={{ block: true, low: b.h < 28 }}
                        style:--c={b.other ? OTHER : b.icon.c}
                        aria-label="{b.name}, {hm(b.a)}부터 {hm(b.b)}까지"
                      >
                        {#if b.h >= 16}
                          {@render badge(b.icon)}
                          <span class="name">{b.name}</span>
                          <span class="len">{dur(b.ms)}</span>
                        {/if}
                        <span class="tip"><strong>{b.name}</strong><span>{hm(b.a)}–{hm(b.b)}, {dur(b.ms)}</span></span>
                      </button>
                    {/if}
                  </li>
                {/if}
              {/each}
              {#if scheduled.now !== null}<li class="now" style:top="{scheduled.now}px"><time>{hm(now)}</time></li>{/if}
            </ol>
          {:else if topicList.length}
            <ol class="topic-list">
              {#each topicList as t}
                <li>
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
          {#snippet bars(key, list, name, icon)}
            <ol class="bars">
              {#each showAll[key] ? list : list.slice(0, TOP) as a}
                <li>
                  {@render badge(icon(a.name))}
                  <span class="name">{name(a.name)}</span>
                  <span class="time">{dur(a.ms)}</span>
                  <span class="bar" style:width="{(a.ms / list[0].ms) * 100}%" style:background={icon(a.name).c}></span>
                </li>
              {/each}
            </ol>
            {#if list.length > TOP}
              <button class="more" aria-expanded={showAll[key]} onclick={() => (showAll[key] = !showAll[key])}>{showAll[key] ? '접기' : `${list.length - TOP}개 더 보기`}</button>
            {/if}
          {/snippet}
          <section>
            <h2>앱별</h2>
            {@render bars('apps', day.apps, appName, (n) => iconOf(n, null))}
          </section>
          <section>
            <h2>사이트별</h2>
            {#if day.domains.length}
              {@render bars('sites', day.domains, (n) => n, (n) => iconOf(null, n))}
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
      <fieldset class="themes">
        <legend>색 테마</legend>
        {#each THEMES as t}
          <label class="check"><input type="radio" name="theme" value={t} bind:group={theme} />{t.name}</label>
        {/each}
      </fieldset>
      <label>
        입력이 없으면 자리 비움으로 볼 시간
        <span><input type="number" min="1" max="240" bind:value={settings.away_minutes} required /> 분</span>
      </label>
      <label>
        시간표에서 앞 활동에 합칠 짧은 전환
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
  main { max-width: 1144px; margin: 0 auto; padding: 1.25rem 2rem 3rem; }
  header { display: flex; justify-content: space-between; align-items: center; gap: 0.75rem 1rem; flex-wrap: wrap; margin-bottom: 1rem; }
  .nav { display: flex; align-items: center; gap: 0.75rem; }
  .nav button { font-size: 1.25rem; line-height: 1; padding: 0.2rem 0.6rem; }
  .nav button:disabled { opacity: 0.35; cursor: default; }
  h1, h2 { font-family: Galmuri, sans-serif; font-weight: 700; }
  h1 { font-size: 1.45rem; margin: 0; }
  h2 { font-size: 1.1rem; margin: 1.75rem 0 0.75rem; }
  .tools { display: flex; gap: 0.5rem; }
  .muted { color: var(--muted); }
  .error { color: var(--bad); }
  .totals { margin: 1rem 0 0; font-size: 1.05rem; }
  .totals strong { font-weight: 600; }

  .board { display: grid; grid-template-columns: minmax(0, 1.6fr) minmax(0, 1fr); gap: 2.5rem; align-items: start; }
  @media (max-width: 820px) { .board { grid-template-columns: 1fr; gap: 0; } }
  .side-col { position: sticky; top: 1rem; }
  .section-head { display: flex; justify-content: space-between; align-items: center; margin: 1.75rem 0 0.75rem; }
  .section-head h2 { margin: 0; }
  .switch { display: flex; border: 1px solid var(--line); border-radius: 4px; overflow: hidden; }
  .switch button { border: 0; border-radius: 0; background: none; padding: 0.2rem 0.75rem; font-size: 0.9rem; color: var(--muted); }
  .switch button.on { background: var(--accent); color: var(--on-accent); }
  .note { margin: 0 0 0.75rem; font-size: 0.9rem; }
  .head-tools { display: flex; align-items: center; gap: 0.5rem; }
  .run { font-size: 0.9rem; padding: 0.2rem 0.75rem; }
  .run:disabled { opacity: 0.5; cursor: default; }
  .progress { display: block; width: 100%; height: 6px; margin: 0 0 0.9rem; }

  .icon {
    width: 20px; height: 20px; border-radius: 3px; flex: none; display: inline-grid; place-items: center;
    font-size: 0.7rem; font-weight: 700; line-height: 1; object-fit: contain;
  }

  .schedule { position: relative; margin-bottom: 1.5rem; }
  .schedule > li { position: absolute; left: 3.65rem; right: 0; }
  .hour { border-top: 1px solid var(--line); }
  .schedule > li > time { position: absolute; right: calc(100% + 0.75rem); white-space: nowrap; font-size: 0.85rem; line-height: 1; color: var(--muted); }
  .gap { padding-top: 0.5rem; font-size: 0.87rem; color: var(--muted); }
  .now { z-index: 1; height: 2px; margin-top: -1px; background: var(--accent); pointer-events: none; }
  .schedule > .now > time { top: -0.4rem; color: var(--text); }
  .block, .group { width: 100%; height: 100%; min-height: 0; padding: 0 0.9rem; color: var(--text); text-align: left; }
  .block {
    position: relative; display: flex; align-items: center; gap: 0.7rem;
    background: color-mix(in oklab, var(--c) var(--mix), var(--panel)); border: 0; border-radius: 4px; cursor: default;
  }
  .slot:hover, .slot:focus-within { z-index: 2; }
  .block:hover { box-shadow: inset 0 0 0 2px var(--c); }
  .block .icon { width: 28px; height: 28px; font-size: 0.85rem; }
  .block .name { min-width: 0; font-weight: 600; }
  .block .len { margin-left: auto; flex: none; font-size: 0.93rem; }
  .block.low { gap: 0.5rem; font-size: 0.8rem; line-height: 1; }
  .block.low .icon { width: 12px; height: 12px; font-size: 0.55rem; }
  .block.low .len { font-size: 0.8rem; }
  .group {
    display: flex; flex-direction: column; justify-content: center; gap: 0.35rem; overflow: hidden;
    background: var(--bg); border: 1px dashed var(--muted); border-radius: 4px; font-size: 0.87rem; line-height: 1.1;
  }
  .group-head { display: flex; align-items: center; gap: 0.5rem; }
  .group-head .icon { width: 14px; height: 14px; font-size: 0.55rem; }
  .group .len, .shorts .len { margin-left: auto; flex: none; }
  .chips { display: flex; align-items: center; gap: 1rem; white-space: nowrap; }
  .chip { display: flex; align-items: center; gap: 0.4rem; min-width: 0; }
  .chips > .muted, .chip .muted { flex: none; }
  .shorts {
    position-area: bottom; position-try-fallbacks: flip-block; margin: 4px 0; width: anchor-size(width); max-height: 60vh; overflow: auto;
    padding: 0.4rem 0.9rem; background: var(--bg); color: var(--text); border: 2px solid var(--text);
  }
  .shorts li { display: flex; align-items: center; gap: 0.6rem; padding: 0.3rem 0; font-size: 0.93rem; }
  .shorts time { width: 2.7rem; flex: none; font-size: 0.85rem; color: var(--muted); }
  .shorts .name { min-width: 0; }
  .more { width: 100%; margin-top: 0.5rem; font-size: 0.87rem; color: var(--muted); background: none; }
  .tip {
    display: none; position: absolute; left: 12px; bottom: calc(100% + 6px); z-index: 3; pointer-events: none;
    flex-direction: column; gap: 0.1rem; min-width: 12rem; max-width: 22rem; padding: 0.5rem 0.75rem;
    background: var(--bg); border: 2px solid var(--text); border-radius: 0;
    font-size: 0.9rem;
  }
  .tip strong { font-weight: 600; }
  .tip span { color: var(--muted); font-size: 0.82rem; }
  .block:hover .tip, .block:focus-visible .tip { display: flex; }
  ol { list-style: none; margin: 0; padding: 0; }
  .topic-list li {
    display: grid; grid-template-columns: auto 1fr auto; column-gap: 0.6rem; align-items: center;
    padding: 0.55rem 0; border-bottom: 1px solid var(--line);
  }
  .topic-list .rename { min-width: 0; padding: 0.15rem 0.4rem; background: var(--bg); border: 1px solid var(--accent); border-radius: 4px; }
  .topic-list .edit { margin-left: 0.6rem; padding: 0.05rem 0.5rem; font-size: 0.78rem; color: var(--muted); opacity: 0; }
  .topic-list li:hover .edit, .topic-list .edit:focus-visible { opacity: 1; }
  .topic-list .spans, .topic-list .detail { grid-column: 2 / -1; color: var(--muted); font-size: 0.82rem; }
  .bars li {
    display: grid; grid-template-columns: auto 1fr auto; align-items: center;
    column-gap: 0.5rem; padding: 0.3rem 0;
  }
  .bars .bar { grid-column: 1 / -1; height: 5px; margin-top: 0.25rem; }
  .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .time { color: var(--muted); font-size: 0.9rem; }

  dialog {
    background: var(--panel); color: var(--text); border: 1px solid var(--line);
    border-radius: 4px; padding: 1.5rem; width: min(520px, 90vw); max-height: 90vh;
  }
  dialog::backdrop { background: rgb(0 0 0 / 0.55); }
  dialog h2 { margin-top: 0; }
  form label { display: flex; flex-direction: column; gap: 0.3rem; margin-bottom: 1rem; }
  form label input[type='number'] { width: 5rem; }
  form label.check { flex-direction: row; align-items: center; gap: 0.5rem; }
  .actions { display: flex; justify-content: flex-end; gap: 0.5rem; margin-top: 1rem; }
  .themes { display: flex; flex-wrap: wrap; gap: 0.25rem 1.25rem; border: 1px solid var(--line); border-radius: 4px; padding: 0.6rem 1rem; margin: 0 0 1rem; }
  .themes legend { padding: 0 0.3rem; font-weight: 600; }
  .themes label.check { margin: 0; }
  .models { border: 1px solid var(--line); border-radius: 4px; padding: 0.75rem 1rem; margin: 1rem 0 0; }
  .models legend { padding: 0 0.3rem; font-weight: 600; }
  .models .model { padding: 0.5rem 0; border-top: 1px solid var(--line); }
  .models .model label { margin-bottom: 0.2rem; }
  .models .model p { margin: 0 0 0.4rem; font-size: 0.85rem; }
  .models .tag { margin-left: 0.5rem; font-size: 0.75rem; color: var(--accent); }
  .models progress { width: 100%; }
  .models .row { display: flex; justify-content: space-between; align-items: center; gap: 0.5rem; }
  .models .consent { background: var(--bg); border-radius: 4px; padding: 0.6rem 0.75rem; }
  .models .consent .row { justify-content: flex-end; }
  .models code { word-break: break-all; }
  .update { display: flex; justify-content: space-between; align-items: center; gap: 0.75rem; margin-top: 1rem; }
  .update .row { display: flex; align-items: center; gap: 0.75rem; }
  .update progress { flex: 1; }
  .small { font-size: 0.82rem; margin: 0.3rem 0 0; }
  .primary { background: var(--accent); color: var(--on-accent); border-color: var(--accent); font-weight: 600; }
</style>
