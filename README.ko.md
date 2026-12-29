<div align="center">

<img src="assets/icon.png" width="112" alt="Private I 로고">

# Private I

Windows용 PC 사용 기록 프로그램. 기록과 AI 처리 모두 내 PC 안에서 한다.

[![CI](https://github.com/nnhs7/private-i/actions/workflows/ci.yml/badge.svg)](https://github.com/nnhs7/private-i/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/nnhs7/private-i)](https://github.com/nnhs7/private-i/releases/latest)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue.svg)](LICENSE)

[English](README.md) · **한국어**

</div>

맨 앞에 있는 창을 기록해 하루를 시간표로 보여준다. 로컬 LLM이 비슷한 활동을 "운영체제 과제", "유튜브(채널) 시청" 같은 주제로 묶는다.

![하루 시간표 화면 (예시 데이터)](assets/screenshot.png)

## 설치

[Releases](https://github.com/nnhs7/private-i/releases/latest)에서 `Private.I_x.y.z_x64-setup.exe`를 받아 실행한다. Windows 10/11 64비트용이다.

코드 서명이 없어 SmartScreen 경고가 뜰 수 있다. **추가 정보 → 실행**으로 넘어간다.

업데이트는 **설정 → 업데이트 확인**에서 한다. 기록과 모델은 유지된다.

## 기능

- 앱별·사이트별 사용 시간
- 하루 시간표와 목록 보기
- 로컬 LLM 주제 정리, 주제 이름 변경
- Chrome, Edge, Whale 주소 인식 (확장 프로그램 불필요)
- 유튜브 채널별 시청 시간
- 자리 비움 감지 (기본 5분, 영상 시청과 전체 화면은 제외)
- 색 테마 4종
- 트레이 상주, 일시정지, Windows 시작 시 자동 실행

## AI 모델

주제 정리를 쓰려면 **설정**에서 모델을 하나 받아야 한다. 모델이 없어도 나머지 기능은 동작한다.

| 모델 | 크기 | 필요 메모리 | 비고 |
|---|---|---|---|
| Qwen3.5 9B | 5.3GB | 약 8GB | 기본값. 주제 이름이 가장 구체적 |
| Gemma 4 E4B | 4.6GB | 약 7GB | 9B보다 빠름 |
| Qwen3.5 4B | 2.6GB | 약 4GB | 메모리 8GB PC용 |

하루가 끝난 뒤 자리를 비우면 자동으로 정리한다. **지금 정리**를 누르면 바로 시작한다. GPU는 Vulkan으로 쓰고, 없으면 CPU로 돌린다.

직접 받은 파일은 `%APPDATA%\PrivateI\models\`에 넣는다. [unsloth](https://huggingface.co/unsloth)의 `Q4_K_M` 파일을 이름 그대로 쓴다.

## 개인정보

기록은 `%APPDATA%\PrivateI\privatei.db`에 저장한다. 이 파일을 지우면 기록이 전부 삭제된다.

| 저장하는 것 | 예 |
|---|---|
| 시작·끝 시각, 자리 비움 여부 | 09:12:03 – 09:40:51 |
| 프로세스 이름 | `chrome.exe` |
| 창 제목 | `받은편지함 - Gmail - Chrome` |
| 브라우저 주소 | `mail.google.com/mail/u/0` (`?`, `#` 뒤는 버림) |
| 채널 이름 | 브라우저에서 재생 중인 영상. Windows 재생 정보에서 읽고, 없으면 `youtube.com/watch` 화면에서 읽는다 |
| 앱·사이트 아이콘 | 실행 파일과 브라우저 캐시에서 복사 |

키 입력 내용, 화면, 클립보드, 파일 내용은 읽지 않는다. 창 제목에 메일 제목이나 문서 이름이 들어갈 수 있고, DB는 아직 암호화하지 않는다.

서버, 계정, 텔레메트리가 없다. 네트워크는 모델을 받을 때와 업데이트를 확인하거나 받을 때, 버튼을 눌러야만 쓴다. 받은 파일은 SHA-256으로 검사한다.

네트워크 코드는 [`crates/net`](crates/net)에만 있다. [`scripts/check-no-network.sh`](scripts/check-no-network.sh)가 CI에서 의존성, 소스, CSP, 빌드된 실행 파일을 검사한다.

<details>
<summary>검사 관련 참고</summary>

- `Cargo.lock`의 `reqwest`는 Tauri의 Android/iOS용 의존성이다. 데스크톱 빌드에는 들어가지 않는다.
- tokio의 소켓 기능은 Tauri 때문에 함께 컴파일된다. 앱 코드에서는 호출하지 않는다.
- llama.cpp의 모델 다운로드 모듈은 호출하는 곳이 없어 링크 단계에서 빠진다.
- WebView2가 없는 PC에서는 설치 프로그램이 Microsoft에서 WebView2를 받는다.

</details>

## 빌드

필요한 것: Rust stable(MSVC), Node.js 20+, Visual Studio Build Tools(C++), CMake, LLVM. GPU 빌드에는 Vulkan SDK도 필요하다.

```sh
git clone https://github.com/nnhs7/private-i.git
cd private-i
npm install

npx tauri dev                    # 개발 실행
npx tauri build                  # CPU 빌드
npx tauri build --features gpu   # Vulkan 빌드
```

설치 파일은 `target/release/bundle/nsis/`에 생긴다.

`tauri dev`가 흰 화면이면 AdGuard 같은 필터링 프로그램이 로컬 연결을 막는 경우다. `msedgewebview2.exe`를 예외로 등록한다.

```sh
cargo test --workspace
sh scripts/check-no-network.sh
```

## 구조

```
crates/core       주소 정리, 자리 비움 판단, 타임라인 계산
crates/store      SQLite
crates/platform   Windows API
crates/ai         제목 정리, 프롬프트, llama.cpp
crates/net        모델·업데이트 다운로드
src-tauri         추적 루프, 트레이, 명령
src               Svelte 5 화면
```

창 전환은 WinEvent 훅으로 받는다. 원본 이벤트를 그대로 저장하고, 짧은 전환 합치기는 화면을 열 때 계산한다. LLM은 활동에 이름만 붙이고 시간 합계는 코드가 계산한다.

## 할 일

- [ ] 주간·월간 보기
- [ ] 앱·사이트 제외 목록
- [ ] DB 암호화
- [ ] 브라우저 확장
- [ ] macOS
- [ ] 코드 서명

## 기여

이슈와 PR을 받는다. 큰 변경은 이슈를 먼저 열어 달라. `crates/net` 밖에서 네트워크를 쓰는 변경은 받지 않는다.

## 라이선스

[GPL-3.0-or-later](LICENSE). 글꼴 Galmuri와 Pretendard는 SIL OFL 1.1이다.
