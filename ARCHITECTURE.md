# PBai 아키텍처 · Go 백엔드 + Svelte 프론트

2026-12-20 · 상태: **승인됨, 단계 0(뼈대) 진행** · 저장소: [PBai_backEnd](https://github.com/1ncarnati0n/PBai_backEnd)(이 문서) · [PBai_front](https://github.com/1ncarnati0n/PBai_front)

PBai는 국내 트랙과 미국 트랙으로 나눈 개인 포트폴리오를 한곳에서 보고, 투자 에이전트와 함께 판단하는 도구다. 지금까지의 Rust · GPUI 데스크톱 앱은 태그 `legacy-rust`(커밋 `e14f896`)에 남기고, 기술 기반을 통째로 바꾼다.

- 제품이 무엇을 하는지는 [제품 정체성](docs/product-identity.md), [핵심 기능](docs/core-features.md), [사용 흐름](docs/user-flows.md), [로드맵](docs/product-roadmap.md)을 따른다.
- 옮겨 올 도메인 규칙과 대조 기댓값은 [이전 목록](docs/port-inventory.md)에 있다.
- 공급자와 스택 조사는 [증권사 API](docs/research/broker-apis.md)와 [스택 버전](docs/research/stack-versions.md)에 있다.

## 0. 왜 바꾸는가

- 시세 차트, 도킹 작업공간, 표를 GPUI에서 직접 만들어야 했다. 웹에는 검증된 부품(lightweight-charts, dockview, TanStack)이 이미 있다.
- Ely 컴포넌트와 gpui 버전이 서로 묶여 업데이트할 때마다 흔들렸다.
- 에이전트, 일정 실행, 원격 접속은 서버 프로세스가 맡는 편이 자연스럽다. 브라우저를 닫아도 일정은 돌아야 한다.

## 1. 전체 구조

```text
브라우저 (PBai_front, Svelte SPA) ─REST /api/v1 + WS /ws/v1─▶  PBai_backEnd (Go, 프로세스 1개 = 출처 1개)
   화면 · 차트 · 상호작용만               Bearer 토큰 · CORS 허용 목록      계산 · 공급자 · 에이전트 · 저장 · 일정
                                                                         ├─ marketdata: mock | toss | kis
                                                                         ├─ SQLite (data/<source>/pbai.db)
                                                                         └─ Claude Messages API (키는 서버 env만)
contracts/  openapi.json(백엔드가 생성, 프론트가 복사) · ws/*.schema.json  ← 둘을 잇는 유일한 연결
```

| | PBai_backEnd | PBai_front |
|---|---|---|
| 맡는 일 | 모든 로직: 공급자 연동, 계산(트랙 · 환노출 · 지표 · 퀀트 · 백테스트 · 리밸런싱), 에이전트, 저장, 일정 | UI · UX: 작업공간, 고품질 차트, 포트폴리오 구성, 퀀트 화면, 대화 |
| 언어 · 핵심 | Go 1.27 · Chi v5 · Huma v2 · SQLite(modernc) · sqlc · Goose | SvelteKit 3 · Svelte 5 · TypeScript · Tailwind 4 · shadcn-svelte |
| 저장소 · 배포 | 별도 저장소. 바이너리 하나, 고정 IP 장비 한 대 | 별도 저장소. 정적 파일, 아무 정적 호스트 |
| 금지 | 정적 파일 제공(embed) | 금융 계산. 서식만 한다 |

### 1-1. 계약

- REST 계약의 원본은 Go 구조체와 Huma 등록 정보다.
- 백엔드의 `cmd/pbai-openapi`가 서버를 띄우지 않고 같은 등록 함수로 `contracts/openapi.json`을 만든다.
- 프론트 저장소는 그 파일의 복사본을 커밋해 둔다. `pnpm sync:api`가 옆 폴더의 백엔드 체크아웃(`PBAI_BACKEND_DIR`, 기본 `../PBai_backEnd`)에서 복사하고 TS 타입을 다시 만든다.
- 프론트는 openapi-typescript로 타입을 만들고 openapi-fetch로 부른다.
- API를 바꾸는 순서: 백엔드에서 바꾸고 `make generate` 결과를 커밋 → 프론트에서 `pnpm sync:api` 후 커밋. 필드를 지우거나 이름을 바꿀 때는 프론트가 따라온 뒤에 지운다.
- WS 메시지는 `contracts/ws/*.schema.json`과 예시 메시지로 고정한다.
- 생성물은 커밋한다. `make generate`를 다시 돌렸을 때 차이가 생기면 검증이 실패한다.

### 1-2. 출처와 프로세스

- **백엔드 프로세스 하나가 출처 하나만 맡는다**(`PBAI_SOURCE=mock|live`).
  - DB 파일도 `data/mock/pbai.db`와 `data/live/pbai.db`로 나눈다.
  - 그래서 LIVE와 MOCK 자료가 한 DB 안에서 섞일 수 없다. 이전 앱의 섞임 버그(캔들 출처 미검증, 출처 없는 과거 행)를 구조로 막는다.
  - 출처를 바꾸려면 다른 프로세스를 띄운다. 프론트는 `/health`가 돌려준 출처를 항상 화면 위에 표시한다.
- **LIVE는 한 장비에서만 돌린다.**
  - 토스증권은 클라이언트당 유효 토큰이 1개뿐이다. 다시 발급하면 이전 토큰이 바로 죽는다.
  - 허용 IP를 등록해야 하고, 등록하지 않은 IP는 403을 받는다.
  - 그래서 LIVE 백엔드는 고정 IP 장비 하나에서만 띄운다. 시작할 때 이 제약을 로그로 알린다.
- **개발은 MOCK이 기본이다.** Mac과 WSL에서 동시에 개발할 때는 둘 다 MOCK으로 띄운다.

### 1-3. 연결과 보안

- **API 키 · 토큰은 백엔드 환경 변수에만 둔다.** 브라우저, 로그, 저장소에 두지 않는다.
- **인증:** 단일 사용자 Bearer 토큰(`PBAI_API_TOKEN`)을 처음부터 필수로 한다.
  - WS는 연결한 뒤 첫 메시지로 인증한다. URL 쿼리에 토큰을 넣지 않는다.
- **바인딩:** 기본은 `127.0.0.1:8780`이다.
  - 루프백이 아닌 주소로 열 때는 TLS나 사설망(예: Tailscale)이 있어야 한다. 이번에는 만들지 않는다.
- **CORS:** `PBAI_ALLOWED_ORIGINS`에 적힌 출처만 허용한다.
  - preflight(OPTIONS)는 인증보다 먼저 처리한다. 그렇지 않으면 `Authorization` 헤더를 단 교차 출처 요청이 모두 실패한다.
- **프론트가 서버를 찾는 법:**
  - 빌드에 서버 주소를 박지 않는다.
  - 처음 열면 연결 설정 화면에서 서버 URL(기본 `http://127.0.0.1:8780`)과 토큰을 받아 `localStorage`에 둔다.
  - 빌드 하나로 Mac · WSL · 상시 서버 어디에나 붙는다.
  - 단일 사용자를 전제한 선택이다. 대신 AI 답변 마크다운은 반드시 sanitize해서 스크립트 주입 경로를 막는다.
- **오류 형식:** 모든 API 오류는 `application/problem+json`(RFC 9457)이다. 인증 미들웨어가 내는 401도 같다.
- **실주문은 없다.** 주문 · 정정 · 취소 API는 구현하지도 호출하지도 않는다.

## 2. 도메인 모델 (백엔드)

### 2-1. 두 트랙

| 트랙 | 담는 것 | 자산군 |
|---|---|---|
| 국내 트랙 (`krw_track`) | 원화로 거래하는 자산 | 국내 주식, 국내 상장 해외 ETF, 원화 현금 |
| 미국 트랙 (`usd_direct_track`) | 달러로 직접 보유하는 자산 | 미국 주식, 미국 ETF, 달러 현금 |

- 트랙은 보유 종목의 시장과 통화로 정한다.
- **실질 통화 노출은 따로 계산한다:** `krw_pure`, `krw_hedged`(H), `krw_unhedged`(UH), `usd_direct`.
  - 국내 상장 해외 ETF 중 환헤지를 하지 않은 종목(UH)은 원화로 거래해도 달러 노출로 센다.
  - 그래서 "원화 ETF만 샀는데 달러 노출이 늘었다"를 설명할 수 있다.
- 지역 노출은 국내 기초자산과 해외 기초자산으로 나눈다.

### 2-2. 규칙

| 개념 | 규칙 |
|---|---|
| 종목 키 | `(market: KR\|US, code)`. 국내 코드는 문자열이고 앞자리 0과 영문 혼합(`0101N0`)을 보존한다. KIS 거래소 코드(NAS/NYS/AMS 등)는 KIS 어댑터 안에서만 쓴다 |
| 통화 판정 | 공급자의 `marketCountry` · `currency` 필드를 먼저 쓴다. "6자리 숫자면 원화" 추정은 쓰지 않는다(영문 혼합 코드를 달러로 오분류함) |
| 분류 | 운용사 접두와 해외 키워드 규칙은 코드가 아니라 데이터 테이블로 둔다. 수동 지정이 먼저다. **분류는 읽을 때 적용하고 스냅샷은 바꾸지 않는다** |
| 금액 | `shopspring/decimal`. 전송은 십진 문자열과 통화 쌍. 반올림은 은행가 반올림(`RoundBank`)으로 이전 테스트 기댓값과 맞춘다. 통계 값(변동성, 상관 등)은 float64로 나눈다 |
| 결측 | 결측은 `null`이고 0이 아니다. 실제 0원은 정상값이다 |
| 시간 | 일봉 키는 timestamp가 아니라 **현지 거래일**(`YYYY-MM-DD`)이다. 토스는 미국 일봉을 현지 자정의 KST 시각으로 적어서, 같은 거래일이어도 서머타임에 따라 시각이 13:00과 14:00으로 바뀐다. 분봉은 UTC 초다. 화면은 KST로 표시하고 미국 종목은 현지 시각을 함께 보인다 |
| 봉 출처 | 봉마다 `source`와 `adjusted`를 기록한다. 토스와 KIS의 수정주가 방식이 다르다 |
| 지표 | 백엔드에서만 계산한다. 워밍업 구간은 `null`이다. 차트, 백테스트, 에이전트가 같은 결과를 쓴다 |

### 2-3. 자료 품질 관문

응답마다 `source`, `asOf`, `quality`(빠진 현금, 추정 환율)를 붙인다. 자료가 불완전하면 무엇을 계속하고 무엇을 막는지 **서비스 계층 한 곳에서** 정한다. 이전 앱은 CLI만 막고 앱 화면은 막지 않았다.

| 상황 | 계속할 수 있는 작업 | 보류할 작업 |
|---|---|---|
| 달러 매수 가능 금액 조회 실패 | 보유 종목과 차트 보기, 직전 정상 조회를 시각과 함께 열람 | 현금을 포함한 총액 확정, 현금을 쓰는 계획, 그 금액을 인용하는 전략 |
| 대체 환율 사용 | 추정임을 표시한 환산값과 원통화 금액 열람 | 확정 환율과 섞은 성과 비교, 그 값으로 확정 계획 저장 |
| 일부 종목 일봉 부족 | 개별 종목과 자료가 있는 기간의 분석 | 빠진 종목을 조용히 빼고 전체 결과로 내보이는 일 |
| AI 미연결 · 응답 오류 | 로컬 계산, 이력, 메모, 체크리스트 | 새 보고서 완료 표시, 불완전한 제안 등록 |
| 현금 누락 · 추정 환율 상태에서 전략 실행 요청 | 위의 계속 가능한 작업, 자료 품질을 밝힌 대화 | **기간 전략 생성(유료 AI 호출)**. 이전 CLI 규칙과 같다 |

### 2-4. 한 결과에 한 가지 계산 기준

| 값 | 고정하는 내용 | 규칙 |
|---|---|---|
| `PortfolioSnapshot` | ID, 시각, 보유 · 현금 · 환율, 항목별 조회 상태 | 조회에 성공한 뒤 추가만 한다. 덮어쓰지 않는다 |
| `AnalysisBasis` | 현재 · 비교 스냅샷 ID, 당시 IPS와 적용 분류, 사용한 일봉 묶음, 계산 규칙 버전 | 계산을 시작할 때 고정한다. 조건이 바뀌면 새 기준을 만든다 |
| `Scenario` | 기준 ID와 사용자가 바꾼 가정 | 미리보기는 임시다. 저장한 안만 이력에 남는다 |
| `Run` | 실행 ID, 종류, 기준 ID, 모델 · 프롬프트 버전, 상태, 토큰, 결과 | 실행마다 따로 둔다. 다시 열 때 외부 서비스를 다시 부르지 않는다 |

### 2-5. 데이터 공급자

`internal/marketdata`에 공급자 인터페이스 하나를 두고 `mock`, `toss`, `kis` 구현을 붙인다. 모의 구현도 실제 구현과 같은 응답 처리 경로(현금 누락, 환율 검증)를 지난다.

| 기능 | 1순위 | 2순위 |
|---|---|---|
| 계좌 · 보유 · 예수금 · 환율 · 장 캘린더 | 토스 | KIS |
| 일봉과 1분봉 | 토스 | KIS |
| 주봉 · 월봉 | 일봉에서 계산 | KIS |
| 실시간 | 토스 WS | KIS WS(미국 무료 지연) |

- 토스 토큰은 프로세스 안에서 하나만 공유한다. 다시 발급하면 WS도 다시 연결한다.
- 토스 호출 제한은 그룹별(계좌 초당 1회, 봉 초당 20회 등)이다. `Retry-After`를 따른다.
- KIS 토큰은 1분에 1회만 발급되므로 만료 시각과 함께 `data/live/`에 저장해 재시작 때 다시 쓴다.

## 3. 투자 에이전트 (`internal/agent`)

에이전트는 Go 서버 안에서 돈다. 브라우저는 실행을 요청하고 진행 이벤트를 받을 뿐이다.

- **루프:** `anthropic-sdk-go/v2`의 Messages API를 수동 루프로 돌린다. 도구 호출마다 서버가 다음을 강제한다.
  - 범위 검사: 출처와 계좌는 서버가 정하고, 모델은 바꾸지 못한다.
  - 인자 검증, 실행 기록, 예산(호출 수 · 토큰).
- **모델 설정:**
  - 기본 `claude-opus-5-5`, 적응형 thinking, 스트리밍.
  - 역할마다 effort를 설정으로 정한다. 이 모델의 기본 effort는 `medium`이라 명시한다.
  - 거절 대비 서버 측 fallback(`fallbacks: "default"`)을 켠다.
  - 모델 ID와 effort는 설정으로 바꿀 수 있다. 에이전트 모델은 Claude만 쓴다. 이전 앱의 GPT 사전분석은 옮기지 않는다.
- **도구:** 백엔드 서비스 계층을 그대로 노출한 읽기 전용 도구다. REST 핸들러와 같은 함수를 부른다.
  - 예: `get_portfolio`, `compare_snapshots`, `get_bars`, `get_indicators`, `fx_exposure`, `simulate_rebalance`, `run_backtest`, `get_notes`.
  - 모든 도구 스키마는 `strict: true`다.
  - 임의 SQL · 파일 · URL · 셸 실행 도구와 주문 도구는 없다.
- **근거:**
  - 도구 결과마다 근거(`evidence_id`, 실행, 종류, 단위, 시점, 자료 품질, 값)를 저장한다.
  - 답변은 근거 ID를 인용한다. 서버는 그 ID가 이번 실행의 것인지 확인한다. 화면의 숫자는 근거에서 채운다.
  - 모델이 낸 금액은 엔진 값과 대조한다. 맞지 않으면 등록 가능한 제안에서 뺀다. 이전 앱에는 이 검증이 없었다.
- **역할:** 리서치, 위험 검토, 어드바이저, 그리고 기간 전략(분기 → 월 → 주 → 일, 상위 보고서를 아래로 넣음)이다.
  - 별도 프레임워크가 아니다. 같은 루프에 "프롬프트 + 허용 도구 + 모델 · effort"를 바꿔 끼운다.
- **실행:**
  - 상태는 대기 · 실행 · 완료 · 실패 · 취소 · 중단이다.
  - 진행은 WS `run.*` 이벤트로 보낸다. 취소는 Go context로 한다.
  - 서버가 다시 시작하면 진행 중이던 실행은 "중단"으로 표시한다. 유료 호출을 자동으로 다시 하지 않는다.
- **에이전트 단계에서 다시 읽을 이전 설계:** `git show legacy-rust:ARCHITECTURE.md`의 §1과 §5. 외부 전송 전에 보여줄 자료 범위, 메모 · 외부 자료의 지시문은 데이터로만 다루기, 대화 삭제 때 지우는 것과 남기는 것, `/clear`를 모델 도구에서 빼기, 대화 · 질문 · 실행 · 근거 · 답변 모델이 있다.
- **일정과 감시**(`internal/jobs`, 나중):
  - 서버에서 돌기 때문에 브라우저를 닫아도 동작한다. 상시 서버로 옮겨도 그대로다.
  - 자동 AI 호출의 기본 허용량은 0회이고, 규칙별 · 하루 한도를 둔다([핵심 기능](docs/core-features.md) §4).

## 4. 프론트 (PBai_front)

- **기본:** SvelteKit 3 + Svelte 5 runes, adapter-static으로 만든 SPA(`ssr=false`, fallback `index.html`), TypeScript strict, Tailwind 4, shadcn-svelte와 bits-ui(어두운 한국어 테마).
- **작업공간:**
  - `dockview-core`를 직접 감싼다. 공식 Svelte 바인딩이 없고, 제3자 패키지는 쓰지 않는다.
  - 패널 등록표: 관심종목, 차트, 보유, 포트폴리오 구성, 퀀트, 에이전트, 노트.
  - 레이아웃은 변경이 끝난 뒤 디바운스해서 백엔드에 저장한다. 브라우저 저장소를 원본으로 쓰지 않는다.
- **차트:**
  - 시세 차트는 lightweight-charts v5 어댑터(`lib/charts`)로 그린다. 캔들, 거래량, 백엔드가 준 지표 시계열을 얹는다.
  - 근거 표시와 그리기 도구는 나중에 primitive 층으로 만든다.
  - TradingView NOTICE 문구와 `attributionLogo`를 반드시 표시한다(라이선스 조건).
  - 포트폴리오 구성(트리맵 · 선버스트)과 퀀트 화면(낙폭, 상관 행렬, 월별 히트맵)은 ECharts로 그린다.
- **데이터:**
  - REST는 openapi-fetch 타입 클라이언트와 @tanstack/svelte-query로 부른다.
  - WS는 탭마다 1개를 두고 종목 · 주기별 구독 수를 센다. 늦게 온 응답은 버린다.
- **금융 계산은 없다.** 프론트는 십진 문자열을 표시용으로 서식만 한다.

## 5. 저장 (`internal/storage/sqlite`)

- **드라이버와 도구:**
  - modernc.org/sqlite(순수 Go, cgo 없음)를 쓴다.
  - Goose 순번 마이그레이션을 바이너리에 넣고 시작할 때 적용한다. 실패하면 요청을 받지 않는다.
  - sqlc는 같은 마이그레이션 디렉터리를 스키마로 읽는다.
- **연결:** DSN `_pragma`를 반복해 WAL, `foreign_keys`, `busy_timeout=5000`을 켜고, 테스트로 적용 여부를 확인한다. 연결은 하나(`SetMaxOpenConns(1)`)로 시작한다.
- **sqlc sqlite 약점은 피해서 쓴다:** RETURNING 별칭, 다중 ON CONFLICT, `LIMIT ? OFFSET ?` 이름 추론.
- **이전 앱에서 배운 것:**
  - 출처는 DB 파일로 나눈다.
  - 스냅샷은 불변이다. 분류를 바꿔도 덮어쓰지 않는다.
  - 액션 테이블을 리포트와 분리한다. 가짜 리포트 행을 만들지 않는다.
  - enum은 평문으로 저장한다(JSON 직렬화 문자열 금지).
  - 메모는 DB가 원본이다. 읽을 때 파일에 쓰지 않는다.
  - 같은 `period_key`의 리포트를 어떻게 다룰지 정한다.
  - IPS는 저장할 때 검증한다(합계 100, 환율 상단 > 하단).
  - 스키마 버전은 Goose가 관리한다.
- **기존 데이터:** 로컬 `data/pbai.db`와 `data/memory/`는 건드리지 않는다. 옮기는 일은 나중 단계에서 원본을 보존한 채 한다.

## 6. 저장소 구조

굵은 항목은 이번 뼈대가 만든다.

```text
PBai_backEnd/                Go 모듈 github.com/1ncarnati0n/PBai_backEnd
  **cmd/pbai-server/**       조립: config → slog → DB → migrate → repo → service → http
  **cmd/pbai-openapi/**      contracts/openapi.json 오프라인 생성
  **internal/config/**       PBAI_SOURCE, PBAI_DB_DIR, PBAI_ADDR, PBAI_API_TOKEN, PBAI_ALLOWED_ORIGINS
  **internal/storage/sqlite/** migrations/ · queries/ · dbgen/(생성)
  **internal/workspace/**    레이아웃 서비스(버전 · 크기 · 빈 레이아웃 검사)
  **internal/transport/httpapi/** chi + Huma 등록, Bearer · CORS 미들웨어, Problem Details
  (이후) internal/domain · classify · marketdata/{mock,toss,kis} · portfolio · indicator
         · quant · backtest · rebalance · agent · jobs · transport/ws
  **contracts/openapi.json** 생성, 커밋함
  docs/                      제품 문서, 조사, 이전 목록
  Makefile                   generate · dev · test · build · verify

PBai_front/                  SvelteKit SPA (pnpm)
  **contracts/openapi.json** 백엔드 계약의 복사본(pnpm sync:api)
  **src/lib/api/**           schema.d.ts(생성) + client.ts + 연결 정보
  **src/lib/workspace/**     dockview-core 래퍼, 패널 등록표(자리 표시 패널 3개)
  **src/routes/**            연결 설정 + 작업공간 + 상태 막대(출처 · 서버 버전 · 연결)
  **e2e/**                   Playwright. 옆 폴더의 백엔드를 임시 DB로 띄워 함께 시험
```

**뼈대가 처음부터 끝까지 동작시키는 한 줄기:**

- 백엔드: `GET /api/v1/health`(버전, 출처, 스키마 버전)와 `GET` · `PUT /api/v1/workspaces/{id}`(레이아웃 JSON과 스키마 버전).
- 프론트: 연결 설정 → dockview 작업공간. 패널을 옮기면 저장하고, 새로고침하거나 서버를 다시 띄워도 복원한다. 상태 막대에 MOCK과 서버 버전을 보인다.

## 7. 단계

| 단계 | 내용 | 끝났다는 증거 |
|---|---|---|
| 0. 뼈대 (이번) | Rust 삭제, 저장소 분리, 계약 파이프라인, 레이아웃 저장 · 복원 | 백엔드 `make verify`, 프론트 `pnpm verify` 통과, 두 프로세스를 따로 띄워 복원 확인 |
| 1. 모의 포트폴리오 | 도메인 · 분류 · 자료 품질 관문 이전, 모의 공급자, 보유 · 트랙 · 환노출 화면 | [이전 목록](docs/port-inventory.md)의 대조 기댓값이 Go 테스트로 통과 |
| 2. 차트 · 지표 | 일봉 저장, 지표, lightweight-charts 패널, 관심종목 | 지표 대조 테스트, 워밍업 `null` |
| 3. 토스 · KIS 연동 | 읽기 전용 실제 연동, 호출 제한, 토큰 공유, WS 실시간 | 모의와 같은 화면이 LIVE에서 동작, 403 · 429 경로 확인 |
| 4. 에이전트 | 루프, 도구, 근거, 실행 기록, 비용 한도 | 근거 없는 금액이 제안에서 빠지는지 테스트 |
| 5. 퀀트 · 백테스트 · 리밸런싱 | 이전 엔진 이전, ECharts 화면 | 이전 대조 기댓값 통과 |
| 6. 일정 · 감시 · 원격 | `internal/jobs`, 상시 서버 배포, TLS 또는 사설망 | 브라우저 없이 일정 실행, 한도 초과 시 멈춤 |

## 8. 개발 환경

- **Mac에서 먼저 시작하고, 이어서 WSL에서 동시에 개발한다.** 두 저장소를 같은 부모 폴더에 나란히 클론한다(`PBai_backEnd/`, `PBai_front/`). 프론트의 계약 복사와 e2e가 이 배치를 가정한다.
- 필요한 도구: Go 1.27, sqlc, goose, Node 22 이상과 pnpm.
- Mac은 Homebrew로 설치한다. WSL 설치 절차는 README에 적는다.
- 개발할 때도 Vite proxy를 쓰지 않는다. :5173에서 :8780으로 교차 출처 요청을 보내 실제 배포와 같은 조건으로 확인한다.
