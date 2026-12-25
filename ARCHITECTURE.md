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
| `AnalysisBasis` | 현재 · 비교 스냅샷 ID, 당시 투자 원칙과 적용 분류, 사용한 일봉 묶음, 계산 규칙 버전 | 계산을 시작할 때 고정한다. 조건이 바뀌면 새 기준을 만든다 |
| `Scenario` | 기준 ID와 사용자가 바꾼 가정 | 미리보기는 임시다. 저장한 안만 이력에 남는다 |
| `Run` | 실행 ID, 종류, 기준 ID, 모델 · 프롬프트 버전, 상태, 토큰, 결과 | 실행마다 따로 둔다. 다시 열 때 외부 서비스를 다시 부르지 않는다 |

### 2-5. 데이터 공급자

`internal/marketdata`에 공급자 인터페이스 하나를 두고 `mock`, `toss`, `kis` 구현을 붙인다. 모의 구현도 실제 구현과 같은 응답 처리 경로(현금 누락, 환율 검증)를 지난다.

| 기능 | 1순위 | 2순위 |
|---|---|---|
| 계좌 · 보유 · 예수금 | 토스 | 없음(KIS는 시세 전용) |
| 환율 · 장 캘린더 | 토스 | KIS(국내 휴장일만. 환율은 계좌 잔고 응답에만 있어 쓰지 않음) |
| 일봉과 1분봉 | 토스 | KIS |
| 주봉 · 월봉 | 일봉에서 계산 | KIS |
| 실시간 | 토스 WS | KIS WS(미국 무료 지연) |

- **KIS는 시세만 쓴다(사용자 결정 2026-12-22).** 계좌 · 잔고 API는 부르지 않고 계좌번호도 받지 않는다. KIS 어댑터는 `AccountReader`를 구현하지 않는다.
- 토스 토큰은 프로세스 안에서 하나만 공유한다. 다시 발급하면 WS도 다시 연결한다.
- 토스 호출 제한은 그룹별(계좌 초당 1회, 봉 초당 20회 등)이다. `Retry-After`를 따른다.
- KIS 토큰은 1분에 1회만 발급되므로 만료 시각과 함께 `data/live/`에 저장해 재시작 때 다시 쓴다.

## 3. 투자 에이전트 (`internal/agent`)

에이전트는 Go 서버 안에서 돈다. 브라우저는 실행을 요청하고, 1초마다 물어 진행을 본다. (2026-12-25 만듦. 아래에서 "나중"이라고 적은 것만 아직 없다.)

- **루프:** `anthropic-sdk-go/v2`의 Messages API를 수동 루프로 돌린다(`internal/agent`). 도구 호출마다 서버가 다음을 강제한다.
  - 범위 검사: 출처와 계좌는 서버가 정하고, 모델은 바꾸지 못한다.
  - 인자 검증, 실행 기록, 예산(질문 하나에 호출 8번 · 5분, 한 달 비용 한도).
- **연동 방식 (사용자 결정 2026-12-25):** 유료 API 키를 서버 `.env`의 `PBAI_ANTHROPIC_API_KEY`에 둔다. 12월 22일의 "구독 로그인으로 쓴다"를 바꾼 것이다. 이름을 `ANTHROPIC_API_KEY`로 하지 않는 것은 Claude Code 같은 CLI가 그 키로 유료 결제하지 않게 하려는 것이다. 모델은 `agent.Model` 포트 뒤에 있어(`agent/claude`, 지어낸 답 `agent/mock`) 다른 연동으로 갈아 끼울 수 있다.
- **비용:** 부르기 전에 그 호출이 가장 비쌀 때의 값을 기록하고, 이번 달 지출에 더해 한도를 넘으면 부르지 않는다. 답이 오면 실제 값으로 바뀐다. 답을 못 받은 호출은 가장 비쌀 때의 값으로 남는다. 자동 재시도는 하지 않는다. 한도는 화면에서 바꾸고 기본은 10달러다.
- **밖으로 나가는 것:** 종목 이름, 비중, 수익률, 날짜, 사용자가 쓴 질문. 금액은 번호만 보내고 값은 서버가 화면에서 채운다. 질문에 적힌 금액 · 계좌번호 · 전화번호 · 메일 · 이름은 가린다. 보낸 글은 실행마다 그대로 남아 화면에서 볼 수 있다.
- **모델 설정:**
  - 기본 `claude-opus-5-6`(`PBAI_AGENT_MODEL`로 바꿈), 적응형 thinking, effort `medium`. 스트리밍은 쓰지 않는다. 숫자를 검사하기 전의 글을 보이지 않기 위해서다.
  - 거절 대비 모델은 같은 값의 이전 세대로 못박는다(`claude-opus-5-5`). `"default"`로 두면 어느 모델이 답할지 몰라 최대 비용을 셀 수 없다.
  - 가격표에 없는 모델은 서버가 켜지지 않는다. 에이전트 모델은 Claude만 쓴다.
- **도구:** 백엔드 서비스 계층을 그대로 노출한 읽기 전용 도구다. REST 핸들러와 같은 함수를 부른다.
  - 있는 것: `get_portfolio`, `get_targets`, `get_returns`, `get_risk`, `get_principles`, `get_alerts`, `get_strategies`, `get_lesson`. 나중: 기록 비교, 일봉과 지표, 노트.
  - 모든 도구 스키마는 `strict: true`다.
  - 임의 SQL · 파일 · URL · 셸 실행 도구와 주문 도구는 없다.
- **근거:**
  - 도구가 내는 숫자마다 번호(`F1`…)를 붙이고 값 · 출처 · 기준일을 서버가 갖는다. 답은 번호를 인용하고, 화면의 숫자는 그 번호에서 채운다.
  - 번호 없는 금액 · 비율 · 배수와 없는 번호는 한 번 고쳐 쓰게 하고, 그래도 남으면 답에서 뺀다. 가르치려고 지어낸 숫자는 "예시"로 표시한다. 질문에 나온 비율은 되풀이해도 된다.
  - 한계: 맞는 번호를 엉뚱한 문장에 붙인 것과, 숫자 없이 쓴 틀린 설명은 걸러지지 않는다. 그래서 숫자마다 이름표와 출처를 함께 보인다.
- **연구 후보** (`internal/agent/propose.go`, `internal/app/research.go`):
  - 논문의 서지와 초록은 서버가 일주일에 한 번 모은다(`app.PaperIndex` 포트, `internal/papers`). AI를 부르는 것은 사용자가 누를 때만이고, 6단계의 비용 한도 · 실행 기록을 같이 쓴다. 계좌 자료는 보내지 않는다.
  - 답은 JSON 스키마로 받는다. 도구는 주지 않는다.
  - 인용은 코드가 확인한다: 색인에 있는 번호인가, 제목이 같은가, 철회되지 않았는가, 옮긴 문장이 초록이나 사용자의 메모에 그대로 있는가. 글의 숫자는 인용문과 규칙에 있는 것만 된다. 한 번 고치게 하고, 그래도 틀리면 이유와 함께 "걸러짐"으로 남긴다. 걸러진 후보는 등록할 수 없다.
  - 에이전트와 연구 서비스에는 전략 등록 · 백테스트 실행 · 승인을 부를 길을 주지 않는다(읽기만 있는 인터페이스). 등록은 사용자가 한다.
- **역할(나중):** 위험 검토, 어드바이저, 그리고 기간 전략(분기 → 월 → 주 → 일, 상위 보고서를 아래로 넣음)이다.
  - 별도 프레임워크가 아니다. 같은 루프에 "프롬프트 + 허용 도구 + 모델 · effort"를 바꿔 끼운다.
- **실행:**
  - 상태는 실행 · 완료 · 실패 · 한도로 멈춤 · 취소 · 중단이다. 한 번에 하나만 돈다.
  - 취소는 Go context로 한다. 진행을 WS `run.*` 이벤트로 보내는 것은 나중에 한다.
  - 서버가 다시 시작하면 진행 중이던 실행은 "중단"으로 표시한다. 유료 호출을 자동으로 다시 하지 않는다.
- **배우기**(`app/learning.go`, `app/lessons.go`): 주제마다 검증된 설명과, 내 계좌 숫자로 만든 문제가 있다. 채점은 서버가 한다. 도움 없이 맞힌 날이 이틀이고 마지막도 맞혔으면 익힌 것으로 친다. 설명을 열거나 AI에게 물은 날의 답은 연습이다. 다시 낼 간격(1 · 7 · 30일)은 근거가 없는 값이라, 기록이 쌓이면 고친다.
- **아직 쓰지 않은 이전 설계:** `git show legacy-rust:ARCHITECTURE.md`의 §1과 §5. 외부 전송 전에 보여줄 자료 범위, 메모 · 외부 자료의 지시문은 데이터로만 다루기, 대화 삭제 때 지우는 것과 남기는 것, `/clear`를 모델 도구에서 빼기, 대화 · 질문 · 실행 · 근거 · 답변 모델이 있다.
- **일정과 감시**(`internal/jobs`. 하루 한 번 계좌 기록만 있고 나머지는 나중):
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
  - 투자 원칙은 저장할 때 검증한다. 저장할 때마다 새 버전이 생기고 예전 버전은 바꾸지 않는다(Goose `00009`).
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

뼈대를 만들 때의 표다. **앞으로 할 일의 순서는 [docs/roadmap.md](docs/roadmap.md)를 따른다.**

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

## 9. 백엔드 내부 구조

2026-12-20. §9-2(수집과 읽기 분리), §9-3(계좌 키), §9-5(관문 세 상태)는 사용자가 결정했다. 나머지(계층 이름, 저장 모양, 오류 표, 이음매)는 제안이며 구현하면서 확정한다. §1~§8은 그대로 두고, 단계 1 첫 조각(커밋 전)을 만들며 드러난 빈칸을 메운다. 첫 조각에서는 핸들러가 공급자와 계산을 직접 불렀고, 스냅샷에 ID와 저장이 없었고, 계좌 구분도 없었다. 그 조각을 여기에 맞춰 고친다(§9-9).

### 9-1. 계층과 의존 방향

```text
입구     transport/httpapi · transport/ws · agent(도구) · jobs   입력 검증과 서식만 한다
           │
           ▼
app      유스케이스 서비스                                         자료 품질 관문, 범위(계좌), 저장, 시계
           │                         │
           ▼                         ▼
engine   classify · analytics ·    포트(인터페이스)               순수 함수: I/O · 현재 시각 · 난수 없음
         indicator · rebalance …   marketdata.AccountReader, store
           │                         ▲
           ▼                         │ 구현
domain   타입과 불변식             어댑터: marketdata/{mock,toss,kis}, storage/sqlite
```

- **입구는 app만 부른다**(`domain`의 타입은 가져와도 된다). REST 핸들러, 에이전트 도구, 일정 작업이 같은 app 함수를 쓴다. 그래야 관문이 한 곳에 있고(§2-3) 도구가 REST와 같은 결과를 낸다(§3).
- **engine은 순수하다.** 같은 입력이면 같은 출력을 낸다. 대조 테스트를 그대로 쓸 수 있고, 저장한 기준(§2-4 `AnalysisBasis`)으로 나중에 다시 계산할 수 있다.
- **어댑터는 domain만 가져온다.** app은 포트 인터페이스로 받고, 조립은 `cmd/pbai-server`가 한다.
- **현재 시각과 ID는 app에 주입한다**(`Clock`, UUIDv7 생성기). 일정 · 감시를 가상 시계로 시험하기 위해서다(로드맵 M4).
- 의존 방향은 `go list -deps`를 읽는 테스트 하나로 검사한다.
- 패키지 이름: 첫 조각의 계산 패키지 `internal/portfolio`는 `internal/analytics`로 바꾸고, 서비스는 `internal/app`에 둔다.

### 9-2. 수집과 읽기를 나눈다

```text
Provider ─수집─▶ Snapshot(불변, ID) ─읽기─▶ 분류 적용(수동 지정 > 규칙) ─▶ Analytics
                                              └ 가정(임시, 요청에만) ─▶ 미리보기 ─저장할 때만─▶ 노트 · 계획
```

| 동작 | API(안) | 외부 호출 | 남는 것 |
|---|---|---|---|
| 수집 | `POST /api/v1/accounts/{account}/snapshots` | 있음. 같은 계좌의 동시 요청은 하나로 합친다(single-flight) | 새 스냅샷 한 건 |
| 읽기 | `GET /api/v1/snapshots/{id}/analytics`, `GET /api/v1/accounts/{account}/analytics/latest` | 없음 | 없음 |
| 가정 | `POST /api/v1/snapshots/{id}/analytics` 본문의 `assumptions`(예: 360750을 `krw_hedged_global`로). 브라우저는 GET에 본문을 보내지 못해 POST로 한다 | 없음 | 없음. 응답이 적용한 가정을 되돌려 원본과 구분한다 |
| 수동 분류 | `PUT` · `DELETE /api/v1/classifications/{market}/{code}`, 목록은 `GET /api/v1/classifications` | 없음 | 분류 행. 스냅샷은 바뀌지 않는다 |

- 계좌 ID는 `GET /api/v1/accounts`로 안다. 서버가 시작할 때 공급자의 계좌를 등록한다. 수집 응답은 새 스냅샷의 분석 결과를 그대로 돌려준다.
- `GET /api/v1/portfolio`는 첫 계좌의 최신 스냅샷을 읽는다. 저장된 것이 없을 때만 한 번 수집한다.
- 토스 계좌 조회는 초당 1회다. 화면을 열 때마다 공급자를 부르지 않고, 다시 열 때 외부 호출 없이 복원한다(M1).
- 분류 우선순위는 **가정 > 수동 지정 > 규칙 표**다. engine은 분류표 하나만 받고, app이 세 겹을 합친다.
- 응답에는 `snapshotId`, 적용한 수동 분류 · 가정, 계산 규칙 버전을 붙인다. 같은 기준으로 다시 열 수 있다.
- **인수 기준(과제 A):** 모의 환율 1400에서 총액 38,883,100원, USD 실효 노출 70.58%이다. 360750을 환헤지로 가정하면 53.59%가 되고, 가정을 빼면 다시 70.58%가 된다. 이 동안 스냅샷 ID와 수량 320주는 그대로다. 숫자는 손으로 검산했다. 모의 기본 환율을 1415.50에서 1400으로 바꾸고, 실패 시나리오와 함께 설정으로 받는다.

### 9-3. 범위: 출처 × 계좌

- 출처는 지금처럼 프로세스와 DB 파일로 나눈다. DB를 처음 열 때 `meta` 테이블에 출처를 적고, 다른 출처로 열면 시작을 거부한다. 파일을 잘못 복사해도 자료가 섞이지 않는다.
- 계좌는 키다. 스냅샷, 노트, 실행, 감시 규칙은 `account_id`를 가진다. 공급자 계좌번호 원문은 저장하지 않고, 마스킹한 표시값과 공급자 참조만 둔다.
- 분류는 종목의 성질이므로 `(market, code)` 기준이고 계좌와 무관하다.
- 단계 1의 모의 계좌는 하나지만 스키마는 처음부터 계좌를 키로 둔다. M0의 "두 계좌 + 모의 계좌가 섞이지 않음" 시험이 이 키에 기댄다.

### 9-4. 스냅샷 저장 모양 (Goose `00002`)

| 테이블 | 열 | 비고 |
|---|---|---|
| `meta` | `id`(항상 1), `source` | 한 행 |
| `accounts` | `id`, `provider_ref`, `masked`, `created_at` | |
| `snapshots` | `id`(UUIDv7), `account_id`, `captured_at` | 추가만 한다 |
| `snapshot_holdings` | `snapshot_id`, `position`(받은 순서), `market`, `code`, `name`, `currency`, 수량 · 가격 · 금액(TEXT 십진) | 분류 열은 없다. 한 스냅샷에 같은 `(market, code)`는 한 번만 들어간다 |
| `snapshot_items` | `snapshot_id`, `item`(`cash:KRW` · `cash:USD` · `fx`), `status`(`ok` · `failed` · `duplicate`), `value`(NULL 가능), `detail` | 항목별 조회 상태 |
| `classifications` | `market`, `code`, `asset_class`, `fx_exposure`, `updated_at` | 수동 지정. 트랙은 저장하지 않고 자산군에서 정한다 |

- 현금 누락을 "항목이 없음"으로 나타내던 이전 방식을 버리고, `snapshot_items`에 상태를 명시한다(§2-4 "항목별 조회 상태"). 환율도 같은 표에 두고, 대체 환율은 `failed` 상태와 사용한 값으로 남긴다(토스는 대체 값을 정하지 않고 NULL로 남기며, 계산할 때 추정으로 표시한다).
- `domain.Snapshot`도 같은 모양(`Items`)으로 바꾼다. 읽는 쪽은 지금처럼 `CashFor`만 쓴다.
- 수동 지정과 가정은 종목 시장과 맞는 자산군만 받는다. 국내 종목에 `us_etf`를 주면 원화 금액이 달러 트랙에서 환율로 곱해지므로 app이 422로 거절한다. 코드는 저장할 때 대문자로 맞춘다. 현금 자산군과, 자산군에 어긋나는 환노출(예: `us_etf` + `krw_pure`)도 거절한다. 스냅샷에 없는 종목의 가정과 중복 가정도 422다.

### 9-5. 자료 품질 관문의 모양

관문은 app 계층의 함수 하나다. engine은 관문이 허용한 부분만 계산한다. 결과는 기능마다 세 가지 상태와 사유로 낸다.

| 상태 | 뜻 | 예 |
|---|---|---|
| `allowed` | 그대로 쓴다 | 완전한 자료 |
| `estimated` | 보여 주되 추정 표시를 붙인다. 저장 · 확정은 하지 않는다 | 대체 환율에서의 비중 경고, 리밸런싱 미리보기 |
| `withheld` | 계산하지 않고 사유만 보인다 | 현금 누락 시 적립금 배분 · 기간 변화 · 현금 계획 · 전략 실행 |

**기능별 규칙** (`internal/app/gate.go`, 2026-12-22 구현):

| 기능 | 현금 누락 · 중복 | 환율만 추정 |
|---|---|---|
| 적립금 배분 `contributionGuidance` | `withheld` | `withheld` |
| 기간 변화 `periodChange` | `withheld` | `withheld` |
| 전략 실행 `strategyRun`(유료) | `withheld` | `withheld` |
| 비중 경고 `ruleWarnings` | `withheld` | `estimated` |
| 현금 계획 `cashPlans` | `withheld` | `estimated`(미리보기만, 저장하지 않음) |
| 위험자산 상한 `principles`의 `assessment` | `withheld` | `estimated` |

위험자산 상한은 사용자가 넣지 않은 값도 함께 본다(`internal/app/principles.go`). 바닥(생활비, 3년 안에 쓸 돈)이나 다른 계좌를 모르면 `withheld`, 감당할 손실액만 없으면 `estimated`다.

- 현금과 환율이 둘 다 문제면 `withheld`이고 사유를 모두 줄바꿈으로 이어 보인다. 실제 0원은 정상이다.
- 기간 변화는 비교할 직전 스냅샷도 완전해야 한다. 지금 관문은 스냅샷 하나만 보므로, 기간 변화를 만들 때 두 스냅샷을 모두 검사한다.
- bool 하나로는 "보이되 표시만 붙임"(Rust의 " (추정 환율)" 경고, 추정 환율 계획의 "저장하지 않습니다")을 나타낼 수 없다.
- 사유 문구는 `DataQuality.notices`와 같은 문장을 쓴다. 화면, 에이전트 프롬프트, 거절 응답이 같은 문장을 보인다.

### 9-6. 오류와 로그

| 오류(app · 어댑터) | HTTP |
|---|---|
| `ErrNotFound` | 404 |
| `ErrInvalid` | 422 |
| `ErrWithheld`(관문이 막은 동작을 요청함) | 409, 본문에 사유 |
| `ErrRateLimited` | 503 + `Retry-After` |
| `ErrUpstreamForbidden`(토스 IP 미등록 403) | 502, IP 등록 안내 |
| 그 밖 | 500. 본문은 일반 문구만 두고 상세는 요청 ID와 함께 로그에 남긴다(§5 함정의 500 문구 노출 해소) |

- 변환은 transport 한 곳에서 한다. app은 HTTP를 모른다.
- 로그는 slog에 요청 ID를 붙인다. 토큰과 계좌번호 원문은 남기지 않는다.

### 9-7. 이음매만 정해 두는 것

- **agent:** app 서비스를 도구로 감싼 어댑터다. app 밖의 저장소나 공급자를 직접 부르지 않는다.
- **jobs:** app 서비스와 `Clock`만 쓴다. 수집은 REST와 같은 single-flight를 공유한다(core-features §4 "중복 방지").
- **ws:** app이 내는 이벤트(`snapshot.captured`, `run.*`)를 `internal/events` 브로커 하나가 받아 구독자에게 나눈다.
- **marketdata:** 기능별로 포트를 나눈다. 단계 1은 `AccountReader`(보유 · 현금 · 환율), 단계 2는 `BarReader`(수정 일봉)다. 일봉도 §9-2처럼 수집과 읽기를 나누고, 받을 때마다 불변 묶음(`bar_sets`)으로 저장한다. 호출 제한과 토큰 공유는 어댑터 안에 둔다.

### 9-8. 테스트 층

| 층 | 무엇으로 | 지키는 것 |
|---|---|---|
| engine | 순수 함수 대조 테스트 | 이전 기댓값, 은행가 반올림, 워밍업 `null` |
| app | 모의 공급자 + 임시 SQLite + 가짜 시계 | 관문, 스냅샷 불변, single-flight, 계좌 분리, 과제 A 숫자 |
| transport | httptest | 계약 모양(nullable, problem+json), 인증 · CORS |
| 구조 | `go list -deps` | 의존 방향 |

### 9-9. 결정할 것과 다음 순서

**사용자 결정 (2026-12-20):**

1. 수집과 읽기를 나눈다(§9-2).
2. 계좌를 지금부터 키로 둔다. 스키마만 그렇게 하고 화면은 계좌 하나다(§9-3).
3. 관문은 세 가지 상태와 사유로 낸다(§9-5).

**순서:**

1. 첫 조각을 고친다. `portfolio`를 `analytics`로 바꾸고, `app.Portfolio` 서비스를 둔다. 핸들러는 app만 부른다. 모의 환율은 1400으로 한다.
2. Goose `00002`와 `snapshot_items`를 만들고, 스냅샷을 수집 · 저장 · 읽는다.
3. 분류 세 겹(가정 > 수동 > 규칙)과 과제 A 인수 테스트를 만든다.
4. 관문과 오류 변환을 만든다.
5. 의존 방향 테스트를 만든다.

2026-12-22에 1 · 2 · 3 · 5단계와 4단계의 오류 변환을 구현했다. 관문 규칙도 같은 날 채웠다(§9-5). 토스 어댑터와 함께 `RateLimitError`(503)와 `ErrUpstreamForbidden` · `ErrUpstreamCredentials` · `ErrUpstream`(502)을 더했다. `ErrWithheld`는 그 오류를 내는 기능을 만들 때 더한다.
