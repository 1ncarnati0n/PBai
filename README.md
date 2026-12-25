# PBai_backEnd

PBai의 백엔드입니다. PBai는 국내 트랙(원화로 거래하는 국내 주식 · 국내 상장 해외 ETF)과 미국 트랙(달러 직접 투자)을 한 포트폴리오로 보고, 투자 에이전트와 함께 판단하는 읽기 전용 도구입니다.

- **이 저장소:** Go API 서버. 계산 · 증권사 연동 · 에이전트 · 저장을 맡습니다.
- **프론트:** [PBai_front](https://github.com/1ncarnati0n/PBai_front). 화면 · 차트 · 상호작용만 맡습니다.
- **두 저장소의 연결:** 이 저장소가 생성하는 `contracts/openapi.json` 계약 하나뿐입니다.

> **재구축 중입니다.** Rust · GPUI 데스크톱 앱은 태그 `legacy-rust`에 남겼습니다. 설계는 [ARCHITECTURE.md](ARCHITECTURE.md)를, 지금 상태는 [작업 기록](docs/history.md) §1을 봅니다.

지금 동작하는 것:

- 계좌 스냅샷(모의 · 토스 실계좌, 읽기 전용)과 두 트랙 분석, 수동 분류와 가정
- 일봉과 이동평균, 종목 검색, 관심종목과 현재가
- 레버리지를 반영한 시장 노출, 같은 자산끼리 묶기, 사용자가 정한 한도의 집중 경고
- 토스 거래내역: 넣은 돈과 결과, 배당 · 이자, 수수료 · 세금, 해마다 합계 (저장하지 않고 다시 읽는다)
- 목표 비중(버전으로 남음), 벗어난 정도, 매도 없이 적립금 나누기
- 성과: 돈을 넣은 날을 반영한 수익률, 같은 돈을 지수 ETF 하나에 넣었을 때와 비교, 기간 변화의 나머지 나누기
- 백테스트: 미국 · 선진국 주식, 미국 국채를 과거 자료로 견줌. 다음 날 체결, 비용 · 세금, 단순한 대안과 비교, 모든 시도 저장
- 에이전트: 내 계좌에 대해 묻고 답을 받는다. 숫자는 서버가 계산한 것만 나오고, 금액은 AI에 보내지 않는다. 한 달 비용 한도(기본 10달러)에 닿으면 멈춘다. 모의 서버는 지어낸 답을 쓴다
- 배우기: 내 계좌 숫자로 만든 문제 7가지. 서버가 채점하고, 도움 없이 맞힌 날로 익혔는지 정한다
- 전략: 결과를 보기 전에 적어 두기, 백테스트, 실제 ETF 가격으로 모의 운용, 사용자 승인, 되돌리기. 주문은 하지 않음
- 낙폭 · 변동성과 알림(낙폭, 위험 상한, 집중, 목표 괴리, 자동 기록 실패). 크게 내린 동안 위험을 늘리는 변경은 7일을 기다려야 저장
- 유저 정보(이름, 출생연도, 총급여 구간). 저장할 때마다 이력이 남는다
- 투자 원칙(떼어 둘 돈, 감당할 손실, 다른 계좌, 전략 갱신 방식)과 거기서 나오는 위험자산 상한. 저장할 때마다 이력이 남는다
- 지난 기록과의 변화, 하루 한 번 자동 기록, 자산 추이
- 작업공간 레이아웃 저장 · 복원, Bearer 인증, CORS

종목을 고르는 퀀트 전략과 리밸런싱은 아직 없습니다.

## 구조

| 경로 | 내용 |
|---|---|
| `cmd/pbai-server` | 서버 실행 파일 |
| `cmd/pbai-openapi` | 서버를 띄우지 않고 `contracts/openapi.json`을 생성합니다 |
| `internal/agent` | 질문에 답하는 루프, 읽기 전용 도구, 숫자 검사, 비용 한도. `claude`는 Anthropic API, `mock`은 지어낸 답 |
| `internal/config` | 환경 변수(`PBAI_*`, `TOSS_*`) |
| `internal/domain` | 스냅샷 · 분류 · 일봉 같은 기본 타입 |
| `internal/classify` | 자산군 · 환노출 · 기초자산 규칙 |
| `internal/analytics` | 두 트랙 분석, 노출, 묶음, 집중, 기간 변화 |
| `internal/indicator` | 지표 계산(순수 함수) |
| `internal/app` | 유스케이스 서비스. 자료 품질 관문이 여기 있습니다 |
| `internal/jobs` | 서버가 스스로 하는 일(하루 한 번 계좌 기록) |
| `internal/marketdata` | 공급자 인터페이스와 구현(`mock`, 읽기 전용 `toss`) |
| `internal/storage/sqlite` | SQLite 연결, Goose 마이그레이션(바이너리에 포함), sqlc 쿼리 |
| `internal/workspace` | 작업공간 레이아웃 서비스 |
| `internal/transport/httpapi` | chi + Huma 라우팅, Bearer 인증, CORS, Problem Details 오류 |
| `contracts/` | 생성된 REST 계약(커밋함) |
| `docs/` | 제품 문서, 조사 기록, Rust 이전 목록 |

## 준비

Go 1.27, sqlc, goose, GNU make가 필요합니다.

**Mac**

```bash
brew install go sqlc goose
make setup
```

**WSL (Ubuntu)**

```bash
# Go 1.27: https://go.dev/dl 의 linux-amd64 압축본을 /usr/local/go 에 풀고 PATH에 /usr/local/go/bin 추가
go install github.com/sqlc-dev/sqlc/cmd/sqlc@v1.31.1
go install github.com/pressly/goose/v3/cmd/goose@v3.30.2   # PATH에 $(go env GOPATH)/bin 추가
make setup
```

## 실행

```bash
cp .env.example .env    # PBAI_API_TOKEN을 채웁니다
make dev                # 127.0.0.1:8780, MOCK
curl -H "Authorization: Bearer $PBAI_API_TOKEN" http://127.0.0.1:8780/api/v1/health
```

- DB는 `data/<출처>/pbai.db`입니다. MOCK과 LIVE는 파일이 다릅니다.
- **LIVE(토스 실계좌, 읽기 전용)**는 `.env`에 `PBAI_SOURCE=live`와 `TOSS_CLIENT_ID` · `TOSS_CLIENT_SECRET`을 넣고 띄웁니다.
- **LIVE는 한 장비에서만 띄웁니다.** 토스증권은 클라이언트당 유효 토큰이 하나뿐이고, 등록한 IP에서만 받습니다. Mac과 WSL에서 동시에 개발할 때는 둘 다 MOCK으로 띄웁니다.
- 브라우저에서 쓰려면 [PBai_front](https://github.com/1ncarnati0n/PBai_front)를 띄우고 연결 화면에 이 서버 주소와 토큰을 넣습니다. 프론트 주소는 `PBAI_ALLOWED_ORIGINS`에 있어야 합니다. 기본값은 :5173과 :4173입니다.
- 서버가 켜져 있으면 매일 한국 시간 07:00에 계좌를 읽어 기록합니다. `PBAI_DAILY_CAPTURE`로 시각을 바꾸거나 `off`로 끕니다.
- 백테스트 자료는 `PBAI_HISTORY`로 고릅니다. `public`은 공개 자료를 내려받고 `mock`은 지어냅니다. 비우면 MOCK 서버는 `mock`, LIVE 서버는 `public`입니다.
- 연구 자료는 `PBAI_RESEARCH`로 고릅니다. `public`은 논문 목록을 일주일에 한 번 읽고(무료, 키 없음) `mock`은 지어냅니다. 비우면 MOCK 서버는 `mock`, LIVE 서버는 `public`입니다. AI가 후보를 찾는 것은 화면에서 누를 때만입니다.
- 에이전트는 `PBAI_AGENT`로 고릅니다. `claude`는 유료 API를, `mock`은 지어낸 답을 쓰고 `off`는 끕니다. 비우면 MOCK 서버는 `mock`, LIVE 서버는 `PBAI_ANTHROPIC_API_KEY`가 있을 때만 `claude`입니다.
- 실주문 기능은 없습니다. 키와 토큰은 이 서버의 환경 변수에만 둡니다.

## 명령

| 명령 | 하는 일 |
|---|---|
| `make generate` | sqlc 코드와 `contracts/openapi.json`을 다시 만듭니다 |
| `make dev` | 서버를 띄웁니다 |
| `make test` | `go vet`, `go test -race` |
| `make build` | `bin/pbai-server` |
| `make verify` | 생성물이 커밋과 같은지 확인한 뒤 test와 build |

API를 바꾸면 `make generate` 결과를 함께 커밋합니다. 프론트는 `pnpm sync:api`로 새 계약을 가져갑니다.

## 문서

- [작업 기록 · 인계](docs/history.md): 지금 상태, 결정, 함정, 다음 할 일
- [아키텍처](ARCHITECTURE.md)
- [제품 정체성](docs/product-identity.md) · [핵심 기능](docs/core-features.md) · [사용 흐름](docs/user-flows.md) · [로드맵](docs/product-roadmap.md)
- [Rust 이전 목록](docs/port-inventory.md) · [조사 기록](docs/research/README.md)
