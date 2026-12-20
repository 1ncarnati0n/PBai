# PBai

**토스증권 Open API(읽기 전용) + Claude API 기반 2-Track 일·주·월·분기 투자 전략 Rust 데스크톱 에이전트**

`PBai`는 국내주식·국내상장 해외ETF(**Track A**)와 미국 달러 직접투자(**Track B**)를 하나의 포트폴리오로 통합 관리하고, **Rust 정밀 정량 계산(`rust_decimal`)** 과 **Anthropic Claude 계층형 전략 분석(분기 → 월간 → 주간 → 일간)** 을 결합한 네이티브 macOS 데스크톱 애플리케이션입니다. UI는 Zed의 GPU 가속 프레임워크 GPUI 기반 컴포넌트 라이브러리인 **`ely-gpui-component`** 로 구축되었습니다.

---

## 핵심 설계 원칙

1. **완전 읽기 전용 (Read-Only) 자문 도구**
   - `pbai-toss` 크레이트에는 주문 생성·정정·취소 API가 구현되어 있지 않습니다.
   - 앱은 계좌 조회, 2-Track 분석, 리밸런싱·적립금 배분 참고안과 **실행 체크리스트**만 생성하며, 실제 매매는 사용자가 토스증권 앱/WTS에서 직접 수행한 뒤 체크리스트 상태를 기록합니다.
   - 추후 별도의 자동매매 실행 에이전트를 분리 구축할 때 연동할 수 있도록 `StrategyAction` 스키마와 SQLite 테이블이 정규화되어 있습니다.
2. **수치 계산과 AI 해석의 역할 분리 (Hallucination 방지)**
   - 평가금액, 손익, 목표 비중 괴리율, 실질 환노출, 월 적립금 배분 수치는 모두 Rust(`pbai-core`)에서 `rust_decimal::Decimal`로 결정론적 계산을 수행합니다.
   - Claude(`pbai-claude`)는 계산된 정량 스냅샷과 투자정책서(IPS), 상위 기간 전략을 전달받아 리스크 진단과 전략적 액션 플랜을 생성합니다.
3. **API 키 보안**
   - `.env`는 `.gitignore`에 포함되어 있으며, `TOSS_CLIENT_SECRET`과 `ANTHROPIC_API_KEY`는 `secrecy::SecretString`으로 감싸져 로그나 디버그 출력에 노출되지 않습니다.
   - 데스크톱 앱 **설정 & IPS** 화면에서는 매일 교체하는 Claude API 키를 **디스크에 저장하지 않고 세션 메모리에만** 즉시 적용할 수 있습니다.

---

## 2-Track 투자 전략 모델

국내 상장 해외ETF(예: `TIGER 미국S&P500`, `KODEX 미국나스닥100(H)`)는 원화로 거래되지만 실질 기초자산이 해외이며 **환노출(UH) / 환헤지(H)** 여부에 따라 통화 노출이 달라집니다. `PBai`는 거래 통화와 실질 기초자산·환노출을 분리해 추적합니다.

```text
전체 통합 포트폴리오 (USD/KRW 환율 통합)
 ├── Track A: 원화 트랙 (KrwTrack)
 │    ├── 국내 개별주식 (KrEquity)                -> 원화 순수 노출
 │    ├── 국내 상장 해외ETF (KrListedGlobalEtf)  -> 환노출(UH) vs 환헤지(H) 자동 판별 + UI 1-클릭 전환
 │    └── 원화 예수금 (KrwCash)
 └── Track B: 미국 달러 직접투자 트랙 (UsdDirectTrack)
      ├── 미국 개별주식 (UsEquity)                -> 달러 직접 노출
      ├── 미국 상장 ETF (UsEtf)                  -> 달러 직접 노출
      └── 달러 예수금 (UsdCash)
```

- **실질 지역 노출**: 한국(`KrEquity`) vs 글로벌(`KrListedGlobalEtf + UsEquity + UsEtf`) vs 현금
- **실질 통화 노출**: 원화/환헤지(`KrwPure + KrwHedgedGlobal + KrwCash`) vs 달러 환노출(`KrwUnhedgedGlobal + UsdDirect + UsdCash`)
- **환율 연동 적립금 가이드**: 현재 `USD/KRW` 환율이 IPS의 저환율/고환율 기준선과 트랙 비중 괴리를 어떻게 만나는지에 따라 월 신규 적립금(`monthly_contribution_krw`)의 Track A / Track B 배분 금액을 계산합니다.

---

## 일 / 주 / 월 / 분기 계층형 전략 엔진

상위 기간에서 수립한 전략과 가이드라인이 하위 기간 분석 프롬프트의 컨텍스트로 자동 주입됩니다.

```mermaid
flowchart TD
    Q["분기 전략 (Quarterly) — IPS·트랙 목표비중·투자논리 점검"] --> M["월간 전략 (Monthly) — 월 적립금 Track A/B 배분·리밸런싱"]
    M --> W["주간 전략 (Weekly) — 주간 성과·환율 기여도·편중 점검"]
    W --> D["일간 전략 (Daily) — KR+US 장 통합 브리핑·오늘의 체크리스트"]
```

| 역할 | 에이전트 | 기본 프로바이더 & 모델 (`Balanced`) | 주요 분석 및 산출물 |
|---|---|---|---|
| **분기 (`Quarterly`)** | 분기 CIO | Claude `claude-opus-5-5` (`high`) | 2-Track 목표 비중 적정성, 핵심 투자 논리(Thesis), 단일종목·현금 한도 재평가 |
| **월간 (`Monthly`)** | 월간 자산배분가 | Claude `claude-opus-5-5` (`high`) | 월 신규 적립금 Track A vs Track B 배분액, 괴리율 기반 리밸런싱 우선순위 |
| **주간 (`Weekly`)** | 주간 리스크 매니저 | Claude `claude-sonnet-5-5` (`medium`) | 트랙별 주간 손익·환율 변화 점검, 섹터/종목 편중 및 차주 대응 시나리오 |
| **일간 (`Daily`)** | 일간 데스크 | Claude `claude-sonnet-5-5` (`medium`) | 국내·미국장 포지션 점검, 오늘 직접 실행할 매수/매도/관망 체크리스트 |
| **어드바이저 (`Advisor`)** | 대화형 어드바이저 | Claude `claude-sonnet-5-5` (`low`) | 현재 2-Track 포트폴리오 및 활성 전략 기반 실시간 Q&A |
| **서브에이전트 (`Subagent`)** | GPT 사전분석·분류 | OpenAI GPT `gpt-6.1-terra` | Claude 실행 전 사전 리스크·UH/H 중복 점검 (Claude·Gemini 제외, GPT 전용) |

- **원클릭 프리셋**: `최고 성능 (Max)`, `균형형 (Balanced)`, `절약·고속형 (Saver)` 지원 + `/v1/models` 실시간 조회 기반 최신 모델 자동 매핑
- **전체 프로세스 프로그레스 바 훅 (`ProgressHook`)**: 계좌 조회 → 정량 분석 → GPT 서브에이전트 사전 점검 → Claude 스트리밍 → SQLite 저장 단계를 데스크톱 상단 배너 및 CLI `stderr` 진행 바로 실시간 표시

---

## 아키텍처 & Cargo Workspace 구성

```text
PBai/
├── Cargo.toml                  # Workspace 루트
├── .env.example                # 환경변수 템플릿
└── crates/
    ├── pbai-core/              # 도메인 모델, .env 설정, 2-Track 분류기, Decimal 정량 분석 엔진
    ├── pbai-storage/           # SQLite 영속성 (스냅샷, IPS, 분류 오버라이드, 전략 리포트, 액션 체크리스트)
    ├── pbai-toss/              # 토스증권 Open API Read-Only 클라이언트 (OAuth2, REST) + MockTossClient
    ├── pbai-claude/            # Anthropic Messages API SSE 스트리밍 클라이언트, 계층형 프롬프트/파서
    ├── pbai-cli/               # 터미널 진단·조회·전략 실행 CLI
    └── pbai-app/               # ely-gpui-component + GPUI 네이티브 데스크톱 UI (TokioBridge 연동)
```

### 데스크톱 앱 (`pbai-app`) 주요 화면
- **대시보드**: 총 자산(원/달러 통합), 평가손익, 실질 달러 환노출, 현금 비중 KPI, Track A vs Track B 비율 바 및 자산군별 괴리율, 실질 기초자산·통화 노출 분해, 월 신규 적립금 배분 가이드, 정량 리스크 경고
- **포트폴리오**: `전체 | Track A | Track B` 필터, 종목별 `원화순수 / 환헤지(H) / 환노출(UH) / 달러직접` 배지, 행 클릭 시 1-클릭 `UH ↔ H` 수동 분류 오버라이드
- **전략 센터**: `일간 / 주간 / 월간 / 분기` 탭, 주입된 상위 전략 표시, Claude SSE 실시간 스트리밍 출력, 구조화 리포트 카드, `[완료]` / `[건너뜀]` 상태가 SQLite에 저장되는 직접 매매 체크리스트
- **AI 어드바이저**: 현재 2-Track 포트폴리오와 활성 전략을 자동 컨텍스트로 사용하는 다중 턴 스트리밍 Q&A 채팅
- **설정 & IPS**: `.env` 리로드, 토스 연결 테스트, 세션 메모리 전용 Claude/GPT API 키 입력, 3종 프리셋 + `/v1/models` 기반 역할별 모델·Effort 구성, IPS 목표 비중·환율 기준선 조정 및 저장
- **공통 컨트롤**: `LIVE ↔ MOCK` 데이터 소스 전환, `다크 ↔ 라이트` 테마 전환, 글로벌 파이프라인 프로그레스 바 배너

---

## 사전 요구사항

- **Rust**: `1.100.1` 이상 (`ely-gpui-component` 의존성 요구사항. GPUI는 공식 `gpui` 0.3.0에 Ely와 같은 `ely-gpui-pre` 패치를 루트 `Cargo.toml`의 `[patch.crates-io]`로 적용)
- **macOS (데스크톱 UI `pbai-app` 빌드 시)**: Xcode 및 Metal Toolchain 활성화 필요

```bash
sudo xcode-select -s /Applications/Xcode.app/Contents/Developer
sudo xcodebuild -license accept
sudo xcodebuild -runFirstLaunch
xcodebuild -downloadComponent MetalToolchain
xcrun -sdk macosx metal --version
```

---

## 환경 설정 (`.env`)

```bash
cp .env.example .env
```

| 변수명 | 설명 | 기본값 |
|---|---|---|
| `TOSS_CLIENT_ID` | 토스증권 WTS Open API 클라이언트 ID | - |
| `TOSS_CLIENT_SECRET` | 토스증권 WTS Open API 클라이언트 시크릿 | - |
| `TOSS_ACCOUNT_SEQ` | 사용할 계좌 시퀀스 (비워두면 첫 번째 `BROKERAGE` 계좌 자동 선택) | 자동 선택 |
| `TOSS_BASE_URL` | 토스증권 Open API 엔드포인트 | `https://openapi.tossinvest.com` |
| `ANTHROPIC_API_KEY` | Claude API 키 (앱 내 설정 화면에서도 세션 단위로 입력/교체 가능) | - |
| `CLAUDE_MODEL_DAILY` | 일간 분석 및 AI 어드바이저용 기본 모델 | `claude-sonnet-5-5` |
| `CLAUDE_MODEL_STRATEGIC` | 주간/월간/분기 전략 분석용 기본 모델 | `claude-opus-5-5` |
| `OPENAI_API_KEY` | 서브에이전트 전용 OpenAI GPT API 키 (Claude·Gemini 제외) | - |
| `OPENAI_SUBAGENT_MODEL` | 서브에이전트용 GPT 모델 ID | `gpt-6.1-terra` |
| `PBAI_DB_PATH` | 로컬 SQLite 데이터베이스 파일 경로 | `data/pbai.db` |
| `DEFAULT_USD_KRW_RATE` | 오프라인/Mock 또는 환율 조회 폴백용 USD/KRW 환율 | `1400.0` |

> **토스증권 Open API 허용 IP 주의**: 토스증권 WTS Open API 설정에 현재 공인 IP가 등록되어 있어야 `403 Forbidden` 없이 조회할 수 있습니다.
> ```bash
> cargo run -p pbai-cli -- ip
> ```

---

## 실행 방법

### 0. Rust 버전
저장소 루트의 `rust-toolchain.toml`이 Rust **1.100.1**을 고정합니다. `ely-gpui-component`의 `ely-*` 크레이트가 `rust-version = "1.100"`을 요구하기 때문입니다. `rustup`이 있으면 첫 `cargo` 실행 때 이 버전을 자동으로 설치합니다. 더 낮은 버전으로 빌드하면 cargo가 `requires rustc 1.100` 오류를 냅니다. Ely 리비전은 `crates/pbai-app/Cargo.toml`의 `rev`로 고정합니다. 올릴 때는 그 리비전의 Ely `Cargo.toml`을 열어 `rust-version`과 `[patch.crates-io]`의 `ely-gpui-pre` rev를 확인하고, 이 파일과 루트 `Cargo.toml`의 `[patch.crates-io]`를 함께 맞춥니다.

### 1. 데스크톱 앱 실행 (`pbai-app`)
```bash
cargo run -p pbai-app
```
> `.env` 키를 아직 입력하지 않은 상태에서도 자동으로 `MOCK` 모드로 시작해 2-Track 포트폴리오 화면을 바로 확인할 수 있습니다.

#### macOS(맥북)에서 실행
1. Xcode와 Metal Toolchain, rustup을 설치합니다: Xcode 설치 뒤 `xcode-select --install`, 그리고 https://rustup.rs 의 설치 명령.
2. 이 README가 있는 브랜치를 받아 앱을 실행합니다. 처음 실행할 때는 Rust 1.100.1과 GPUI · Ely(공개 저장소)를 내려받아 빌드하므로 몇 분 걸립니다.
   ```bash
   git clone -b <이 브랜치> https://github.com/1ncarnati0n/PBai.git && cd PBai
   cargo run -p pbai-app
   ```

#### Windows(WSL2)에서 실행
WSLg로 창이 뜹니다. GPUI는 빌드할 때 fontconfig · xkbcommon · wayland · vulkan 등의 개발 헤더가 필요합니다.
```bash
sudo apt install libfontconfig-dev libfreetype-dev libxkbcommon-dev libxkbcommon-x11-dev \
  libxcb1-dev libx11-dev libx11-xcb-dev libwayland-dev libvulkan-dev libzstd-dev libasound2-dev
```
sudo를 쓸 수 없으면 같은 패키지를 `apt-get download`로 받아 `dpkg-deb -x`로 사용자 폴더에 풀고, `PKG_CONFIG_SYSROOT_DIR` · `PKG_CONFIG_PATH` · `LIBRARY_PATH`를 그 폴더로 지정해도 빌드됩니다. 이때 풀린 `*.so` 링크는 `/usr/lib/x86_64-linux-gnu`의 실제 라이브러리를 가리키게 고칩니다.

리눅스 쪽에 한글 글꼴이 없으면 글자가 네모로 나오니, 예를 들어 Windows 글꼴을 사용자 글꼴 폴더에 연결합니다.
```bash
mkdir -p ~/.local/share/fonts/windows-ko
ln -sf /mnt/c/Windows/Fonts/malgun.ttf /mnt/c/Windows/Fonts/malgunbd.ttf ~/.local/share/fonts/windows-ko/
fc-cache -f ~/.local/share/fonts
```

### 2. CLI 실행 (`pbai-cli`)
```bash
# 1) 환경 및 토스 API 연결 점검
cargo run -p pbai-cli -- check
cargo run -p pbai-cli -- check --live

# 2) 포트폴리오 조회 & 2-Track 정량 분석 (스냅샷 SQLite 저장)
cargo run -p pbai-cli -- portfolio --mock   # Mock 데이터
cargo run -p pbai-cli -- portfolio          # 토스증권 실계좌

# 3) 일 / 주 / 월 / 분기 전략 분석 (Claude 실시간 스트리밍 + SQLite 저장)
cargo run -p pbai-cli -- analyze quarterly
cargo run -p pbai-cli -- analyze monthly
cargo run -p pbai-cli -- analyze weekly
cargo run -p pbai-cli -- analyze daily --note "오늘 장전 체크"

# 4) 저장된 리포트 및 액션 체크리스트 관리
cargo run -p pbai-cli -- history
cargo run -p pbai-cli -- action <ACTION_ID_PREFIX> done --note "직접 매수 완료"

# 5) 투자정책서(IPS) 및 멀티 에이전트 관리
cargo run -p pbai-cli -- ips show
cargo run -p pbai-cli -- models
cargo run -p pbai-cli -- agents show
cargo run -p pbai-cli -- agents preset max --sync
```

### 3. 전체 테스트 실행
```bash
cargo test --workspace
```

---

## 브랜치 흐름
`main`에 바로 올리지 않고 `rev`를 staging으로 거칩니다.

```
작업 브랜치(예: gpui/restore) ──PR──▶ rev ──확인 후 PR──▶ main
```
1. 작업은 `rev`에서 딴 브랜치에서 합니다.
2. 끝나면 `rev`로 PR을 열고, `rev`에서 빌드 · 테스트(`cargo test --workspace`)와 앱 실행을 확인합니다.
3. `rev`가 괜찮으면 `rev → main` PR로 올립니다. `main`에는 `rev`를 거친 것만 들어갑니다.

---

## 향후 로드맵

[모의 시안 열기](docs/pbai-preview.html) · [③ 사용자 경험](docs/user-flows.md) · [④ 화면 비교](docs/ui-review.md)

[PBai 제품 설계 로드맵](docs/product-roadmap.md)에서 개인 자산관리, 투자 리서치, 전문 AI 협업을 연결하는 설계 순서와 첫 검증 과제를 확인할 수 있습니다.

기존 기능 후보의 진행 상태와 우선순위는 설계 2단계에서 다시 점검합니다.

- [ ] 토스증권 Open API WebSocket(`wss://openapi-ws.tossinvest.com/ws/v1`) 실시간 체결가 UI 반영
- [ ] 캔들 API(`GET /api/v1/candles`) 연동 종목별 차트 시각화
- [ ] 추후 별도 분리 모듈 형태의 승인형 자동매매 실행 에이전트 연동

## 면책 조항
본 소프트웨어는 정보 조회 및 AI 기반 투자 전략 보조를 위한 **읽기 전용** 개인용 도구입니다. 생성되는 분석과 체크리스트는 투자 권유나 수익 보장이 아니며, 모든 최종 투자 판단과 주문 실행 책임은 사용자 본인에게 있습니다.
