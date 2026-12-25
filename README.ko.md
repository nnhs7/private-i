<div align="center">

<img src="assets/icon.png" width="112" alt="Private I 로고">

# Private I

**내 하루를 뒤쫓는 사설탐정. 수사 기록은 내 컴퓨터 밖으로 나가지 않아요.**

Private I는 실제로 맨 앞에 띄워 둔 창을 조용히 기록하고,
하루가 끝나면 시간표와 앱별·사이트별 사용 시간으로 보여줘요.

[![CI](https://github.com/nnhs7/private-i/actions/workflows/ci.yml/badge.svg)](https://github.com/nnhs7/private-i/actions/workflows/ci.yml)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue.svg)](LICENSE)
![Platform: Windows](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-informational)
![Network: only when you click](https://img.shields.io/badge/network-only%20when%20you%20click-success)

[English](README.md) · **한국어**

</div>

---

## 기능

- **맨 앞 창만 자동으로.** 맨 앞에 있는 창의 프로세스 이름과 창 제목을 기록해요.
  창을 닫고 틀어 둔 음악이나 뒤에서 돌아가는 앱은 세지 않아요.
- **확장 프로그램 없이 브라우저 주소까지.** Chrome, Edge, Whale에서는 Windows UI Automation으로
  주소창을 읽어요. 읽지 못하면 창 제목만으로 동작해요.
- **정직한 자리 비움.** 키보드와 마우스 입력이 5분(설정 가능) 없으면 자리 비움으로 보고,
  자리 비움은 마지막 입력 시각부터 시작해요. 영상을 보거나 전체 화면 게임을 하는 중에는 자리 비움으로 보지 않아요.
  화면을 잠그면 바로 자리 비움이에요.
- **하루 시간표.** 날짜를 고르면 몇 시부터 몇 시까지 무엇을 했는지 세로 시간표나 목록으로, 앱 아이콘과 앱별·사이트별
  사용 시간과 함께 보여줘요. 30초(설정 가능) 미만의 짧은 전환은 앞뒤 활동에 합쳐서 보여줘요.
- **내 PC 안의 AI가 정리하는 주제.** 하루가 끝나면 PC에서 돌아가는 언어 모델이 그날을 "운영체제 과제",
  "스타듀 밸리"처럼 실제로 한 일의 이름으로 묶고 주제마다 걸린 시간을 보여줘요. 주제마다 한 시간대도
  시간표에 나오고, 영상은 "유튜브(채널) 시청"처럼 채널별로 묶고,
  10분이 안 되는 채널은 "유튜브 시청"으로 합쳐요. 자리를 비운 사이에 실행되고, **지금 정리**를 누르면 진행 막대와 함께 바로 정리해요. GPU가 있으면 Vulkan으로, 없으면 CPU로 돌아가요.
- **트레이에 상주.** 트레이 메뉴에서 추적 일시정지·재개, 오늘 회고 열기, 종료를 할 수 있어요.
  Windows를 켜면 자동으로 실행돼요(끌 수 있어요).
- **가벼움.** 주기적으로 확인(폴링)하지 않아요. 맨 앞 창이나 창 제목이 바뀔 때만 Windows가 깨워 줘요.
  창을 닫아 두면 CPU를 거의 쓰지 않는 작은 프로세스 하나만 남아요.

## 개인정보

Private I에는 서버도, 계정도, 텔레메트리도 없어요. 인터넷에 연결하는 건 직접 버튼을 눌렀을 때뿐이에요.
AI 모델을 받을 때, 업데이트를 확인하고 받을 때요. 기록은 어디에도 보내지 않아요.
믿지 않으셔도 돼요. [직접 확인할 수 있어요](#직접-확인하는-방법).

### 무엇을 기록하나요

| 항목 | 예 |
|---|---|
| 시작·끝 시각 | 09:12:03 – 09:40:51 |
| 프로세스 이름 | `chrome.exe` |
| 창 제목 | `받은편지함 - Gmail - Chrome` |
| 주소 (브라우저만) | `mail.google.com/mail/u/0`: 도메인과 경로만 저장해요. `?`나 `#` 뒤는 저장 전에 잘라내요. |
| 자리 비움 여부 | 예 / 아니오 |
| 앱 아이콘 | 이름 옆에 보여 주려고 프로그램 파일에서 한 번 가져와요 |
| 사이트 아이콘 | 이 PC에 있는 브라우저 자체 아이콘 캐시에서 한 번 복사해요. 인터넷에서 받지 않아요 |
| 유튜브 채널 | `youtube.com/watch` 페이지에서만 화면의 채널 이름을 읽어요 |

키 입력 내용, 화면 캡처, 클립보드, 파일 내용은 기록하지 **않아요**.
입력은 마지막 입력이 *언제* 있었는지만 Windows에 물어봐요.

창 제목에는 메일 제목이나 문서 이름 같은 개인적인 내용이 들어갈 수 있어요. 지금은 그대로 저장해요.
추적 제외 목록과 DB 암호화는 [로드맵](#로드맵)에 있어요.

### 어디에 저장하나요

`%APPDATA%\PrivateI\privatei.db` SQLite 파일 하나에 AI가 만든 주제와 함께 저장해요. 자동으로 지우는 기록은 없어요.
이 파일을 지우면 기록이 모두 사라져요.

### 무엇을 보내나요

아무것도 보내지 않아요.

### 직접 확인하는 방법

- 네트워크 코드는 [`crates/net`](crates/net) 크레이트 한 곳에만 둘 수 있어요. 정해진 Hugging Face 주소에서 모델
  파일을 받고, 앱에 들어 있는 SHA-256 값과 맞는지 확인해요. 업데이트는
  GitHub에서 최신 릴리스를 확인하고, 받은 설치 파일이 GitHub에 표시된 SHA-256과 맞는지 확인해요. 그 밖에는 아무것도 보내지 않아요.
- [`scripts/check-no-network.sh`](scripts/check-no-network.sh)가 push할 때마다 CI에서 실행되고, 다음 중 하나라도 어기면 실패해요.
  1. `crates/net`을 거치지 않고 Windows나 macOS 빌드에 HTTP·WebSocket 라이브러리(reqwest, hyper, ureq 등)가 들어가 있다.
  2. `crates/net` 밖의 Rust 코드가 소켓이나 Windows 네트워크 API를 쓰거나, 다른 프로그램을 실행한다.
  3. 화면(WebView)의 CSP가 앱 자신과의 통신 외에 다른 연결을 허용한다.
  4. 프론트엔드에 `fetch`, `XMLHttpRequest`, `WebSocket`, 페이지 이동, 외부 URL이 있다.
  5. 빌드된 실행 파일이 Windows HTTP 라이브러리(`WinHTTP`, `WinINet`, `URLMon`)를 참조한다.
     Rust 의존성 검사로는 보이지 않는 llama.cpp 같은 C++ 코드까지 확인돼요.
- AI 모델은 디스크에 있는 파일이고, 앱 안의 llama.cpp가 실행해요. 기록이 들어가고 주제가 나올 뿐, 다른 곳을 거치지 않아요.
- 폰트는 Windows 기본 폰트를 써요. 실행 중에 내려받는 것은 없어요.

<details>
<summary>알아 두면 좋은 점</summary>

- `Cargo.lock`에 `reqwest`가 있는 건 Tauri가 Android와 iOS에서 쓰기 때문이에요. 데스크톱 빌드에는
  컴파일되지 않아요. 그래서 검사는 대상별 실제 의존성 트리를 확인해요.
- Tauri의 비동기 런타임(tokio)에는 소켓 기능이 함께 컴파일돼요. Tauri가 macOS에서 중복 실행을 막는 데
  쓰는 기능이에요. Private I 코드는 이것을 호출하지 않고, 위 2번 검사가 이를 확인해요.
- llama.cpp 소스에는 모델을 내려받는 선택 모듈이 있어요. Rust 바인딩이 항상 이 모듈을 컴파일하지만, 앱에서
  부르는 곳이 없어서 링커가 빼 버려요.
- 화면은 Microsoft WebView2가 그려요. 위의 CSP가 외부 연결을 막아요.
- WebView2가 없는 PC에서는 설치 프로그램이 Microsoft에서 WebView2를 내려받아요. Windows 11과 최신
  Windows 10에는 기본으로 설치되어 있어요. 설치 과정의 일이고 기록과는 관계없어요.

</details>

## 설치

[Releases](https://github.com/nnhs7/private-i/releases)에서 `Private.I_x.y.z_x64-setup.exe`를 내려받아 실행하세요.

> [!NOTE]
> 아직 코드 서명이 없어서 Windows SmartScreen이 "알 수 없는 게시자" 경고를 띄울 수 있어요.
> **추가 정보 → 실행**을 누르세요.

Windows 10 또는 11(64비트)이 필요해요.

업데이트는 **설정 → 업데이트 확인**을 누르거나 새 설치 파일을 직접 실행하면 돼요. 앱만 바뀌고 기록과 모델은 그대로 남아요.

### AI 모델

주제 정리에는 모델 파일이 필요해요. **설정**에서 모델을 고르고 **받기**를 누르면, 무엇을 어디서 받는지 먼저
보여 준 뒤에 받아요. PC 메모리에 맞는 모델을 추천해 줘요.

| 모델 | 크기 | 메모리 | |
|---|---|---|---|
| Qwen3.5 9B (기본) | 5.3GB | 8GB쯤 | 주제 이름이 가장 구체적 |
| Gemma 4 E4B | 4.6GB | 7GB쯤 | 더 빠르지만 조금 덜 구체적 |
| Qwen3.5 4B | 2.6GB | 4GB쯤 | 메모리 8GB인 PC용 |

[unsloth](https://huggingface.co/unsloth)에서 위 모델의 `Q4_K_M` 파일을 직접 받아 이름 그대로 `%APPDATA%\PrivateI\models\`에 넣어도 돼요.
모델이 없어도 나머지 기능은 그대로이고, 주제 칸에 모델이 없다고 표시돼요. 8GB 이상인 GPU가 있으면 하루 정리가
1분에서 몇 초로 줄어요.

## 소스에서 빌드하기

**필요한 것**

- [Rust](https://rustup.rs) (stable, MSVC 툴체인)
- [Node.js](https://nodejs.org) 20 이상
- Visual Studio Build Tools의 **C++를 사용한 데스크톱 개발**
- [CMake](https://cmake.org)와 [LLVM](https://llvm.org) (llama.cpp 빌드용)
- [Vulkan SDK](https://vulkan.lunarg.com) (GPU 빌드에만 필요)
- WebView2 런타임 (Windows 11에는 기본 설치)

```sh
git clone https://github.com/nnhs7/private-i.git
cd private-i
npm install

npx tauri dev       # 개발 모드로 실행
npx tauri build     # 설치 파일: target/release/bundle/nsis/
npx tauri build --features gpu   # 같은 빌드에 Vulkan GPU 가속 포함
```

> [!TIP]
> `tauri dev`에서 창이 흰 화면으로만 보이면, 로컬 통신을 필터링하는 광고 차단·보안 프로그램(예: AdGuard)이
> 개발 서버 연결을 끊고 있을 수 있어요. `msedgewebview2.exe`를 필터링 예외에 추가하세요.
> 배포용 빌드는 영향을 받지 않아요.

**테스트와 검사**

```sh
cargo test --workspace
sh scripts/check-no-network.sh                              # 소스와 의존성
sh scripts/check-no-network.sh target/release/privatei.exe  # 빌드된 실행 파일까지
```

**무엇이 기록되는지 보기**

```sh
cargo run -p privatei-store --example today      # 최근 24시간의 원본 기록 (앱이 켜져 있어도 돼요)
cargo run -p privatei-store --example today 1    # 최근 1시간
cargo run -p privatei-platform --example probe   # 추적기가 지금 보는 것 (DB에 쓰지 않아요)
cargo run --release -p privatei-ai --example topics -- 2026-12-23            # 모델에 넘길 줄
cargo run --release -p privatei-ai --example topics -- 2026-12-23 model.gguf # 그날을 주제로 묶기 (DB에 쓰지 않아요)
```

## 동작 방식

```
crates/
  core/       OS와 무관한 규칙: 주소 정리, 자리 비움·영상 판단, 타임라인 계산 (I/O 없음, 테스트 있음)
  store/      SQLite 저장소. 스키마는 여기에만 있어요
  platform/   OS별 코드: 지금은 os_windows.rs, 나중에 os_macos.rs
  ai/         하루를 주제로: 제목 정리, 프롬프트, llama.cpp, 묶기 (네트워크 없음)
  net/        네트워크를 쓸 수 있는 유일한 크레이트: 모델 다운로드
src-tauri/    앱: 추적 루프, 트레이, 화면과 통신하는 명령
src/          화면 (Svelte 5)
```

**원본은 원본 그대로.** `events` 테이블에는 행을 추가하기만 하고, 진행 중인 활동의 끝 시각만 늘려요.
짧은 전환 합치기를 비롯한 정리는 날짜를 열 때마다 원본에서 계산해요. 그래서 규칙을 바꾸면 지난 기록 전체에
적용돼요. 앱별 합계는 원본으로 계산해요.

**폴링이 아니라 이벤트.** 맨 앞 창과 창 제목 변경에 WinEvent 훅을 등록하고, 제목 훅은 맨 앞 프로세스 하나로
좁혀 둬요. 그 외에는 10초에 한 번 깨어나 자리 비움 여부만 확인해요. 주소창은 브라우저 창이나 제목이 바뀔 때만 읽어요.

**주제.** 먼저 창 제목을 정리해요(숫자, 진행 표시, " - YouTube" 같은 꼬리말 제거). 그다음 같은
(앱, 사이트, 제목)끼리 시간을 합쳐서 하루 수천 건을 수십 줄로 줄여요. 모델은 줄마다 무엇에 대한 것인지와
무엇을 했는지만 적어요. 같은 대상의 줄이 한 주제가 되고 시간 합계는 코드가 계산하니, 모델이 계산을 틀릴 일이
없어요. 출력은 문법으로 제한해서 항상 해석할 수 있어요.

날마다 이름이 같게 나오도록, 창 제목이 거의 하나이고 프로그램 이름과 비슷한 프로그램(`TFT`, `Endfield` 같은 게임)은
모델 대신 그 제목을 주제 이름으로 쓰고, 모델에는 앞뒤 날짜의 주제 이름을 같이 보여줘요. 목록 보기에서 주제 이름을
바꾸면 지난 날짜와 앞으로의 날짜 모두 그 이름으로 나와요.

**저절로 바뀌는 제목.** 터미널의 진행 표시나 `(3) 받은편지함` 같은 숫자는 제목을 스스로 바꿔요.
같은 앱·같은 사이트에서 제목만 바뀐 경우, 입력이 없으면 무시하고 기록 하나는 최소 10초 이어 붙여요.

## 로드맵

- [x] 맨 앞 창 추적, 자리 비움 판단, 브라우저 주소
- [x] 하루 시간표와 앱별·사이트별 사용 시간
- [x] 트레이, Windows 시작 시 실행, CI의 네트워크 없음 검사
- [x] 로컬 LLM으로 하루를 주제별로 묶기 (llama.cpp 내장, Vulkan GPU 가속)
- [x] 앱 안에서 모델 받기 (동의한 뒤 한 번만), 가벼운 PC용 작은 모델 고르기
- [ ] 주간·월간 회고
- [ ] 앱·사이트 추적 제외 목록, DB 암호화
- [ ] 선택 사항인 브라우저 확장 (Native Messaging, 네트워크 포트 사용 안 함)
- [ ] macOS 지원
- [x] 앱 안에서 업데이트 확인과 설치
- [ ] 코드 서명된 설치 파일

## 기여하기

버그 제보와 Pull Request를 환영해요. 큰 변경은 먼저 이슈로 이야기해 주세요.

Pull Request를 보내기 전에 `cargo test --workspace`와 `sh scripts/check-no-network.sh`를 실행해 주세요.
`crates/net` 밖에 네트워크 접근을 추가하는 변경은 받지 않아요.

## 라이선스

[GPL-3.0-or-later](LICENSE).

GPL은 일부러 골랐어요. 누구나 Private I를 쓰고, 공부하고, 고칠 수 있지만, 추적 기능을 넣은 비공개 버전을
배포할 수는 없어요. 수정본은 같은 조건으로 공개해야 해요.
