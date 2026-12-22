# 작업 기록 · 다음 세션 인계

마지막 갱신: 2026-12-22. 새 세션은 이 문서와 [ARCHITECTURE.md](../ARCHITECTURE.md)부터 읽는다.

## 1. 지금 상태 (한눈에)

| 저장소 | 브랜치 | 뼈대 커밋 | 상태 |
|---|---|---|---|
| [PBai_backEnd](https://github.com/1ncarnati0n/PBai_backEnd) | `main` | `5318c08` | Go API 뼈대. `make verify` 통과 |
| [PBai_front](https://github.com/1ncarnati0n/PBai_front) | `main` | `47e67b0` | Svelte SPA 뼈대. check · test · build · e2e 통과 |

- **단계 0(뼈대)을 끝냈다.** 동작하는 기능은 다음과 같다.
  - 서버 연결 화면
  - dockview 작업공간(자리 표시 패널 3개)
  - 레이아웃 저장 · 복원
  - Bearer 인증, CORS, Problem Details 오류
- **단계 1(모의 포트폴리오)을 진행 중이다.** 스냅샷 저장 · 분류 · 가정까지 했다. 남은 것은 §6의 2026-12-22 항목에 있다.
- Rust · GPUI 앱은 태그 `legacy-rust`(`e14f896`)에만 남아 있다. 원격 브랜치 `rev`, `rune/*`도 Rust 시절 것이다.

## 2. 새 폴더에서 시작하기

두 저장소를 **같은 부모 폴더에 나란히** 클론한다. 프론트의 계약 복사(`pnpm sync:api`)와 e2e가 `../PBai_backEnd`를 찾는다.

```bash
mkdir -p ~/dev/pbai && cd ~/dev/pbai
git clone https://github.com/1ncarnati0n/PBai_backEnd.git
git clone https://github.com/1ncarnati0n/PBai_front.git
git -C PBai_backEnd fetch --tags          # legacy-rust 태그 (이전 목록의 줄 번호 기준)

cd PBai_backEnd && make setup && make verify
cp .env.example .env                      # PBAI_API_TOKEN 채우기
cd ../PBai_front && pnpm install && pnpm exec playwright install chromium && pnpm verify
```

- **필요한 도구:** Go 1.27, sqlc 1.31, goose 3.30, Node 22 이상, pnpm 10, GNU make.
  - Mac은 `brew install go sqlc goose pnpm`으로 설치한다.
  - WSL 설치 절차는 백엔드 README에 있다.
- **WSL에서는 아직 한 번도 돌려 보지 않았다.** 처음 돌릴 때는 Playwright 시스템 라이브러리(`playwright install-deps chromium`)부터 확인한다.
- **원래 Mac에서는 백엔드 로컬 폴더 이름이 `xDev/PBai`다.** 그 폴더에서 프론트를 돌릴 때는 `PBAI_BACKEND_DIR=../PBai`를 준다.

## 3. 어떻게 여기까지 왔나

1. **Rust 앱 리뷰.** 구조와 UX를 점검해 고칠 점을 찾았다. 새 구현에서 반복하면 안 될 것들이다.
   - 앱의 전략 분석에 자료 품질 관문이 없었다(CLI에만 있었다).
   - 캔들의 출처(LIVE/MOCK)를 검사하지 않았다.
   - 분류를 바꾸면 같은 ID의 스냅샷을 덮어썼다.
   - 메모 `.md` 파일을 읽을 때 덮어썼다.
   - 스키마 버전이 없었다.
   - 보조 텍스트 대비가 3.36:1이었다.
   - 미국 장 판정이 UTC-5로 고정되어 있었다.
   - 삭제와 `/clear`에 확인 단계가 없었다.

   상세는 [이전 목록](port-inventory.md) §7에 있다.
2. **제품 방향.** 사용자가 원하는 것은 "Zed처럼 빠르고, TradingView처럼 시각화가 자유롭고, 블룸버그 터미널처럼 분석이 통합된" 금융 소프트웨어다.
   - 처음에는 Rust 네이티브 + GPUI + 자체 차트 엔진을 검토했다.
   - gpui 0.3.0으로 옮기는 PR #4까지 만들었으나 닫았다.
3. **기술 기반 교체 결정.** 사용자가 준 명세(Quant-Terminal-SPEC)를 바탕으로 정했다. 명세 원본은 저장소에 없고, 핵심은 다음과 같다.
   - 스택: Svelte 5 + SvelteKit SPA, Go + Chi v5 + Huma v2, SQLite + sqlc + Goose.
   - SvelteKit은 UI만 맡고, 지표 · 전략 계산은 Go가 맡는다.
   - REST는 `/api/v1`(Huma), WS는 `/ws/v1/...`이다.
   - 봉 시각은 UTC 초로 다루고, 지표 워밍업 구간은 `null`이다.
   - sqlc와 Goose는 같은 migrations 디렉터리를 쓴다.
   - 명세의 단계: 모의 데이터 + 도킹 + 관심종목 + 차트 + 지표 → 실데이터 → 리서치 · 백테스트 → 모의 매매.
4. **사용자 결정** (이 순서로 나왔다):
   - Rust를 완전히 지우고 다시 구현한다.
   - 데이터는 토스증권 API와 한국투자증권(KIS) API를 쓴다. 읽기 전용이다.
   - PR #4는 닫는다.
   - 축은 "국내 트랙 · 미국 트랙 · 투자 에이전트"이고, 아키텍처와 뼈대부터 만든다.
   - 에이전트 루프는 Go 서버가 Messages API로 직접 돌린다(Managed Agents 아님).
   - 실행은 Mac에서 먼저 하고, 이어서 WSL에서 동시 개발, 나중에 상시 서버로 간다. 인증과 원격 접속은 처음부터 고려한다.
   - 프론트와 백엔드를 완전히 분리한다. 백엔드는 로직과 기능, 프론트는 UI · UX, 고품질 차트, 포트폴리오 구성, 퀀트 UX를 맡는다. 배포도 따로 한다.
   - 저장소를 PBai_backEnd(기존 PBai 이름 변경)와 PBai_front(신규)로 나눈다.
   - 둘 다 `main`에 올린다.
5. **조사.** 결과는 `docs/`에 저장했다.
   - [증권사 API](research/broker-apis.md): 토스와 KIS가 각각 무엇을 주는지, 제약, 역할 분담.
   - [스택 버전](research/stack-versions.md)
   - [Rust 이전 목록](port-inventory.md): 옮길 규칙 · 공식 · 대조 기댓값.
6. **설계 승인 → 뼈대 → 저장소 분리 → main 반영.**

## 4. 꼭 지킬 제약

- **실주문은 없다.** 주문 · 정정 · 취소 API는 구현하지도 호출하지도 않는다.
- **키와 토큰은 백엔드 환경 변수에만 둔다.** 브라우저, 로그, 저장소에 두지 않는다. `.env`, `data/`, DB · WAL · SHM 파일은 커밋하지 않는다.
- **LIVE 백엔드는 한 대만 띄운다.**
  - 토스는 클라이언트당 유효 토큰이 1개라서 다시 발급하면 이전 토큰이 죽는다.
  - 허용 IP를 등록해야 하고, 등록하지 않은 IP는 403을 받는다.
  - 개발은 MOCK으로 한다.
- **기존 데이터를 지우거나 덮어쓰지 않는다.** 원래 Mac의 `data/pbai.db`와 `data/memory/`는 Rust 시절 사용자 데이터다. 옮기는 일은 나중 단계에서 원본을 보존한 채 한다.
- 커밋과 push는 사용자가 요청할 때만 한다.
- 모델 기본값은 `claude-opus-5-5`, 적응형 thinking, effort는 명시한다. Claude만 쓰고 GPT 서브에이전트는 옮기지 않는다.

## 5. 뼈대를 만들며 알게 된 것 (함정)

| 항목 | 내용 |
|---|---|
| TypeScript | 프론트는 **TS 6.0.3**이다. TS 7(네이티브)에는 `ts.factory` JS API가 없어서 openapi-typescript 7.13이 바로 죽는다. pnpm override로는 peer 의존성을 바꿀 수 없다 |
| dockview | `dockview-core` 8.11.1 배포본에는 CSS가 없다. 같은 버전의 `dockview` 패키지에서 `dockview/dist/styles/dockview.css`만 가져온다. 둘의 버전을 같이 올린다. CSS가 없어도 e2e는 통과했기 때문에, 패널이 좌우로 나란한지 검사하는 단계를 테스트에 넣었다 |
| SvelteKit 3 | `svelte.config.js`를 읽지 않는다. 설정은 `vite.config.ts`의 `sveltekit({ adapter: ... })`에 둔다. `$lib`는 없어졌고 `#lib/...`(package.json `imports`)를 쓴다. `.ts` 파일은 확장자까지 적는다. tsconfig는 `"extends": "$app/tsconfig"`다 |
| shadcn-svelte | 1.8.2가 Kit 3의 tsconfig 형식을 읽지 못해 init이 실패한다. 아직 넣지 않았고, 화면은 Tailwind만 쓴다. 첫 실제 컴포넌트가 필요할 때 다시 시도하거나 bits-ui를 직접 쓴다 |
| Huma | 임베드한 구조체의 path 파라미터를 읽지 않는다(`putWorkspaceInput`에 필드를 반복해 적었다). chi 미들웨어가 내는 401은 Huma가 서식을 맞춰 주지 않으므로 `writeProblem`으로 같은 RFC 9457 모양을 만든다. 핸들러가 오류를 그대로 돌려주면 500 응답에 내부 문구가 들어가므로 반드시 `problem(ctx, err)`를 거친다 |
| CORS | preflight는 인증보다 먼저 처리한다. 브라우저는 preflight에 `Authorization`을 보내지 않는다 |
| SQLite | modernc DSN은 `_pragma`를 하나씩 반복해 쓴다(WAL, foreign_keys, busy_timeout). 테스트가 실제 적용 여부를 확인한다. 연결은 하나(`SetMaxOpenConns(1)`)로 시작했다 |
| sqlc sqlite | `RETURNING` 별칭, 다중 `ON CONFLICT`, `LIMIT ? OFFSET ?` 이름 추론에 문제가 있어 이런 문법은 피한다. `STRICT` 테이블은 문제없다 |
| Go 모듈 | `github.com/1ncarnati0n/PBai_backEnd`(대문자 포함) |
| 레이아웃 저장 | 프론트는 저장된 레이아웃을 읽기 전에는 저장하지 않는다(`canSave`). 읽기에 실패했을 때 기본 레이아웃이 사용자 레이아웃을 덮어쓰지 않게 하기 위해서다 |
| lightweight-charts | 차트를 붙일 때 NOTICE 문구와 `attributionLogo`를 반드시 표시한다(라이선스 조건) |

## 6. 다음 할 일

> **2026-12-20 방향 전환 (사용자 결정). 아래 내용보다 이것이 우선한다.**
> - Rust의 **공식 · 휴리스틱**(분류 키워드, 대체 환율 1400, 반올림 기준, 적립금 배분식, 리밸런싱 수식, 대조 기댓값)은 **옮기지 않는다**.
> - **도메인 개념**(두 트랙, 자산군, IPS)과 **기능**(리밸런싱, 퀀트, 백테스트, 기간 전략)은 유지한다. 규칙은 교과서와 과학적 근거에 기대어 새로 정한다.
> - 완료 기준은 "Rust 대조 기댓값 통과"에서 새로 정한다(제품 시나리오 등).
> - 조사 완료(2026-12-20), 사용자 결정 대기: architecture-spine · quant-evidence · paleologo-notes · price-adjustment · ai-critique · judgment-record (`docs/research/README.md`). 결정이 나면 ARCHITECTURE §2 · §7 · §9와 CLAUDE.md를 한 번에 고친다.
> - 보고서 사이에서 바로잡은 것:
>   - 토스 OpenAPI 1.2.32에 `GET /api/v1/transactions`(BUY · SELL · DEPOSIT · WITHDRAWAL · DIVIDEND)가 있다(직접 확인). broker-apis.md에는 빠져 있다.
>   - 백테스트는 시도 횟수만이 아니라 모든 변형의 수익 시계열을 남겨야 한다(paleologo-notes가 quant-evidence A5를 고침).
>   - architecture-spine의 판단 일지 출처 일부(Kahneman 일지 권고, GJ Open 해소 기준 사전 고정, Mellers 수치)는 judgment-record에서 확인되지 않았다.
> - 실무서 4권(Hilpisch 3권, Karasan) 조사도 끝났다: `practitioner-books-notes.md`. 결과 숫자는 근거로 쓰지 않고, EWMA 변동성 · VaR 사후검증 · t+1 체결 · 단순 기준 비교를 가져온다.
> - **새 방향(사용자, 2026-12-20):** 에이전트가 개인 재무 자문만이 아니라 퀀트 투자와 금융수학을 **가르친다**(앱 안의 튜터 역할 + 개발하면서 배우기).
> - **WSL2로 옮기느라 멈춘 조사 (2026-12-20). 다시 띄워야 한다. 보고서는 아직 하나도 쓰이지 않았다.**
>   - `afml-notes.md`: López de Prado AFML. 백테스트 엔진이 강제 · 저장할 것(DSR · PBO · CPCV · 엠바고)과 RAS의 관계, HRP 대 1/N, 메타 라벨링의 범위.
>   - `factor-ml-notes.md`: Bali–Engle–Murray EAP · Coqueret–Guida MLFI · Grinold–Kahn(책 없음, 2차 자료). 포트폴리오 정렬 · Fama–MacBeth를 작은 유니버스에서 쓸 수 있는지, 기본 법칙의 breadth, 종목 선정 연구 플랫폼으로 범위를 넓힐지.
>   - `allocation-theory-notes.md`: Nagel(PDF) · Palomar(온라인 무료 전문). 10~30종목 롱온리에서 표본 밖으로 견고한 배분법, 공분산 추정에 필요한 기간, 무작위 다중 백테스트.
>   - `tutor-learning.md`: AI 튜터 · 학습과학 근거(Bastani, Kestin, 풀이 예제 효과, 인출 연습, 전문성 역전), 튜터 역할의 허용 · 금지, 학습 기록, 커리큘럼 초안.
>   - 공통 질문: 그대로 쓸 것 / 범위 확장이 필요한 것(자료 · 인프라) / 앞선 조사를 고치는 것 / 계산 종류와 자료가 없을 때의 관문 동작 / 학습 모듈로 쓸 만한가(선수 수학, 대응 모듈, 읽을 절).
>   - 붙여 준 추천 목록의 주장(NYU · EPFL FIN-607 · HKUST · 베이징대 · FIU · Stevens 강의 채택, 한국어판)은 미확인이다. 조사하던 에이전트가 FIU 채택은 확인했다고 남겼지만, 본 세션이 직접 보지 않았다.
>   - 책 원본은 `docs/ref/`에 있고 git에서 뺐다(저작권). **새 컴퓨터로 직접 복사해야 한다.** 본문 텍스트 변환은 세션 임시 폴더에서 했으므로 다시 해야 한다. EPUB은 압축을 풀어 xhtml을 텍스트로 바꾸고, PDF는 `pdftotext`(poppler)를 쓰면 된다.
> - 그 전까지 아래 "단계 1" 목록과 [이전 목록](port-inventory.md)은 **참고용**이다. port-inventory §7의 버그 목록은 반복하지 말아야 할 교훈으로 유지한다.

**2026-12-22 실계좌로 전체 화면 점검:**
- 임시 DB와 실제 브라우저로 보유 · 분류 · 차트 · 관심종목을 모두 열었다. 보유 전 종목의 차트가 열렸고 화면 오류는 없었다. 종목별 손익 합 = 트랙 손익.
- 모의 자료에서는 보이지 않던 것을 고쳤다(PBai_front `fix/live-check`):
  - 이름이 코드와 같은 미국 ETF가 두 번 적혔다.
  - 종목을 눌러 차트를 열면 그 자리에 멈춘 마우스 때문에 과거 날짜의 값이 나왔다. 이제 마우스가 실제로 움직여야 날짜를 고른다.
  - 마지막 봉이 상승(빈 봉)이면 현재가 선이 사라졌다.
  - 가려진 탭에서 복원된 차트가 최근 6개월이 아니라 전체 기간으로 열렸다. **함정: dockview의 가려진 패널은 폭이 0이라 그때 정한 차트 범위는 버려진다.**
  - 다른 쪽을 쓰는 동안 숨은 탭 글자의 대비가 2.26:1이었다(→ 4.66:1).
- 남은 한계: 레버리지 ETF(2배 등)도 노출을 1배로 센다. 토스 `/stocks`의 `leverageFactor`로 배수를 알 수 있다. 미국 종목의 원화 손익은 매수 때 환율이 아니라 지금 환율로 환산한 값이다.

**2026-12-22 관심종목 현재가와 등락:**
- API: `POST /watchlist/quotes`. 공급자를 부르므로 GET이 아니다. 저장하지 않는다. 화면은 열 때, 종목을 더할 때, 그리고 보이는 동안 30초마다 부른다.
- **함정: 국내 전일 종가로 토스 일봉 종가를 쓰면 틀린다.** 토스 국내 일봉은 20:00 애프터마켓 가격으로 끝난다. 공식 기준가는 KRX 정규장 종가다(005930 2026-12-21: 일봉 186,200, 기준가 185,600). 차트의 국내 일봉도 같은 자료이므로 KRX 종가와 다르다.
- 그래서 국내는 장 캘린더에서 전 거래일 정규장 마감 시각을 얻고, 그 10분 뒤까지의 1분봉 종가를 쓴다. 마감 동시호가는 15:30이 아니라 15:31 봉에 찍힌다. 미국은 일봉 종가가 정규장 종가다.
- 대조(2026-12-22, 토스 랭킹의 `basePrice`): 국내 110개 중 109개, 미국 60개 중 59개 일치. 국내 하나(273940)는 전날 봉이 없다(신규 상장으로 보임). 전일 종가를 모르면 등락은 `null`이다.
- **알려진 한계:** 미국 배당락일에는 배당만큼 더 내린 것으로 나온다. BIL이 그랬다(종가 91.58, 토스 기준가 91.26, 배당락으로 추정). 국내 권리락일은 확인하지 못했다.
- 전일 종가는 종목 · 거래일마다 한 번만 받아 메모리에 둔다. 35종목 첫 조회 2.7초, 그다음 0.2초.
- KIS 복수종목 시세(`FHKST11300006`, 30개씩)의 `inter2_sdpr`도 30개 모두 같은 기준가를 준다(서버 밖 스크립트로 확인). 토스만으로 되어 붙이지 않았다.
- 손익 · 등락 색(`signClass`)을 캔들과 같게 했다: 상승 빨강, 하락 파랑. 부호를 함께 적는다. `ui-review.md`의 "색은 등락 방향을 뜻하지 않는다"는 아직 고치지 않았다.

**2026-12-22 종목 검색과 관심종목:**
- API: `GET /securities?q=`(검색, 최대 20개와 전체 개수), `GET /watchlist`, `PUT` · `DELETE /watchlist/{market}/{code}`. 추가와 빼기는 바뀐 목록 전체를 돌려준다. 저장은 Goose `00004`.
- 토스 종목 목록(`/stocks/all`)은 거래소 7곳을 초당 1회로 받는다. 실제로 15,723종목이고 모두 받는 데 10초쯤 걸린다. DB에 넣지 않고 메모리에 하루 둔다. 서버가 켜질 때 미리 받는다. 하루가 지나면 옛 목록으로 답하면서 뒤에서 새로 받고, 실패하면 옛 목록을 두고 5분 뒤 다시 받는다.
- **읽기는 공급자를 부르지 않는다는 규칙의 예외:** 검색과 관심종목 추가는 목록이 없거나 하루가 지났으면 종목 목록을 받는다. 계좌 자료나 시세는 부르지 않는다. 관심종목 읽기와 빼기는 공급자 없이 된다.
- 거래소 하나라도 실패하거나 주요 거래소가 비면 목록 전체를 버린다. 일부만 있으면 "없는 종목"으로 잘못 보인다.
- 검색 순서: 코드 일치 → 코드 앞부분 → 이름 앞부분 → 이름 일부. 같은 순위에서는 주식이 먼저고 이름이 짧은 쪽이 먼저다. 토스는 미국 종목 이름을 한글로 준다. 그래서 `apple`로는 애플을 찾지 못한다(영문 이름은 `/stocks` 다건 조회에만 있다).
- 화면은 PBai_front `src/lib/watchlist`(브랜치 `feat/watchlist`). 이름을 누르면 차트가 열린다. 빼면 되돌리기가 나오는데, 되돌리면 목록 맨 뒤로 간다.
- 남은 것: 순서 바꾸기, 영문 이름 검색.

**2026-12-22 일봉과 차트 API (단계 2의 백엔드 첫 조각):**
- API: `POST /charts/{market}/{code}/bar-sets`(수집), `GET /charts/{market}/{code}/latest`와 `GET /bar-sets/{id}/chart`(읽기, 외부 호출 없음). 프론트 `feat/chart-panel`이 이 계약으로 차트 패널을 만들었다.
- 저장(Goose `00003`): 받을 때마다 전체 구간(최대 1000봉, 약 4년)을 새 불변 묶음 `bar_sets` · `bars`로 저장한다. **두 번 받은 봉을 한 시계열로 잇지 않는다.** 분할이 생기면 과거 수정주가가 모두 바뀌는데 토스는 알려 주지 않는다.
- 미완성 봉: 현지 20:00(국내 애프터마켓과 토스 미국 거래일의 끝) 전에 받은 당일 봉은 `finished: false`이고 지표에서 뺀다. 수집 시각은 받기 시작한 때로 적는다.
- 지표: `internal/indicator`의 단순이동평균 20 · 60 · 120일. 워밍업은 `null`. RSI 등은 정의를 정한 뒤 더한다(횡보 시 50/100 문제).
- 토스 실제 응답에서 확인한 것: 페이지는 겹치지 않는다. 거래정지일은 시가 = 고가 = 저가 = 종가, 거래량 0이다. 없는 종목은 404 `stock-not-found`. 소문자 티커도 받는다. 시장을 받지 않으므로 응답 통화로 시장을 확인한다. `adjusted=false`는 분할 전 원가격을 준다(005930 2018-05-03: 2,650,000 대 수정 53,000).
- 프론트 차트 패널(PBai_front `src/lib/charts`): 보유 종목 이름을 누르면 열린다. 저장된 일봉을 먼저 읽고, 404일 때만 받는다. 보던 종목은 dockview 패널 `params`로 레이아웃에 저장된다. 글자로 보이는 숫자는 서버의 십진 문자열이고, 부동소수 변환은 그리는 위치에만 쓴다.
- 캔들 색(임시 기본값, 사용자 확인 대기): 상승 빈 봉 빨강 · 하락 찬 봉 파랑. 한국 관행을 따르되 모양으로도 구분한다(WCAG 1.4.1). 이동평균도 색과 선 모양을 함께 다르게 했다. `ui-review.md`의 "색은 등락을 뜻하지 않는다"와 어긋나므로 확정되면 한쪽을 고친다. 보유 표의 손익 색도 같게 했다(위 항목).
- 결정 대기: 원가격도 함께 저장할지(price-adjustment.md §7의 C안). 표는 `adjusted` 열로 둘 다 담을 수 있고 지금은 수정주가만 받는다.
- 남은 것: 묶음 정리(갱신할 때마다 최대 1000행이 쌓임), 자동 수집, 분봉, KIS.

**2026-12-22 토스 읽기 연결 (단계 3의 계좌 읽기를 앞당김, 사용자 결정):**
- `internal/marketdata/toss`: 계좌 · 보유 · 매수 가능 금액 · 환율. GET과 토큰 발급만 한다. `PBAI_SOURCE=live`에서 쓰고, 키 이름은 사용자의 `.env`를 따라 `TOSS_CLIENT_ID` · `TOSS_CLIENT_SECRET`이다(`PBAI_` 없음).
- 실계좌로 한 번 확인했다: 보유 종목, 현금 두 통화, 환율을 모두 정상으로 읽었다. 수량 × 현재가 = 평가액. 같은 종목이 두 줄로 온 경우는 없었다(온다면 여전히 수집이 실패한다).
- 정한 것:
  - 환율은 `midRate`(매매기준율)를 쓴다. `rate`는 매수 환율이라 스프레드가 붙는다.
  - 환율 조회가 실패하면 값을 저장하지 않는다(NULL). 계산은 `analytics`의 1400으로 하고 추정으로 표시한다. **1400은 방향 전환 때 옮기지 않기로 한 값이다.** 직전 정상 환율로 바꿀지 정해야 한다.
  - 시장 · 통화가 KR/KRW, US/USD가 아니거나 금액이 빠진 보유 종목이 있으면 수집 전체를 거절한다.
- 오류: IP 미등록 · 키 오류 · 증권사 장애는 502, 호출 한도는 503과 `Retry-After`다.
- **사용자 결정:** Claude와 Codex는 API 키가 아니라 구독으로 쓴다. ARCHITECTURE §3(Messages API 직접 호출, Claude만)과 어긋난다. 에이전트 단계 전에 연동 방식과 약관을 확인하고 고친다.
- **사용자 결정:** KIS는 일단 시세만 쓴다. 계좌는 토스만 읽는다. 실전 키로 토큰 발급과 국내 현재가 조회가 되는 것을 확인했다(서버 밖 스크립트).
- 남은 것: KIS 시세 연결(`KIS_*`는 아직 읽지 않음), WS.

**2026-12-22 자산관리 기반 (ARCHITECTURE §9-9의 2 · 3 · 5단계와 4단계의 오류 변환):**
- 만든 것:
  - Goose `00002`: `meta` · `accounts` · `snapshots` · `snapshot_holdings` · `snapshot_items` · `classifications`.
  - 수집(`POST /accounts/{account}/snapshots`, 겹친 요청은 하나로 합침)과 읽기(`analytics/latest`, `snapshots/{id}/analytics`)를 나눴다. 읽기는 공급자를 부르지 않는다.
  - 분류 세 겹(가정 > 수동 > 규칙). 과제 A(70.58 → 53.59 → 70.58, 스냅샷 ID와 320주 그대로)가 app과 HTTP 테스트에 있다.
  - 오류 변환은 `httpapi/problem.go` 한 곳이다. 500 본문에는 요청 ID만 나가고 상세는 로그에 남는다(§5 Huma 함정 해소).
  - 의존 방향 테스트 `internal/deps_test.go`. 새 패키지는 표에 적어야 통과한다. `workspace`가 `dbgen`을 바로 쓰는 것은 예외로 적어 두었다.
- `GET /portfolio`는 저장된 최신 스냅샷을 읽는다. 하나도 없을 때만 수집한다. 그래서 프론트의 새로고침 버튼은 수집 API를 부른다. **백엔드와 프론트를 함께 반영해야 한다.** 옛 프론트는 새로고침을 눌러도 시각이 바뀌지 않는다.
- `app.Gate` 규칙을 채웠다(ARCHITECTURE §9-5 표). 상태는 응답의 `gates`로 나가고, 이를 지켜야 할 기능(적립금 · 경고 · 계획 등)은 아직 없다. 만들 때 각자 자료 품질을 다시 판단하지 말고 이 결과를 쓴다.
- 아직 남은 것: IPS · 경고 · 적립금 · 기간 변화 · 리밸런싱, 스냅샷 목록 API, 수동 분류 · 가정 화면.
- 함정: 공급자가 같은 종목을 두 줄로 주면 수집 전체가 실패한다(UNIQUE). 토스 실계좌에서는 아직 나오지 않았다.
- 함정: 연결이 하나라서 트랜잭션 안에서는 `WithTx` 쿼리만 쓴다. 시각은 고정 폭으로 저장한다(RFC3339Nano는 끝의 0을 지워 문자열 정렬이 틀어진다).

**2026-12-20 프론트 UX 시안 (결정 대기):**
- Claude Design 캔버스 [PBai 프론트 와이어프레임](https://claude.ai/artifact/Ry7SAqqVwYb5hTDM2WKYvr)(소유자만 열림)에 두 안을 그렸다. 생성 스크립트는 프론트 저장소 `docs/wireframes/`에 있다.
  - **1안 · 흐름 화면:** 왼쪽 탐색 5개(오늘의 점검 · 종목 리서치 · 알림함 · 근거 노트 · 자동화) + 가운데 dockview + 오른쪽 근거 영역. 사용자 평: 눈에 들어오는 게 없다.
  - **2안 · 차트 터미널(사용자가 이 방향으로 다듬으라고 함):** 상단 템플릿 탭(점검 · 차트 · 백테스트 · 리서치), 같은 색 배지끼리 종목 연동, 데이터 창, 워밍업 빗금, 평균단가 선, 지표 추가 창, 비교 모드(공통 기간), 백테스트(규칙 블록 · 자산 곡선 · 월별 히트맵), AI 아일랜드(답의 숫자가 차트 표시와 근거 칩으로 이어짐, 유료 분석 실행 전 확인).
  - 참고: clypt.ai(템플릿 + 위젯 터미널, AI 아일랜드), knowns-ui.com(KPI 카드 · Share Bar · 게이지 · 히트맵 · Permission Request · 세그먼트 컨트롤의 생김새를 빌림). Knowns UI는 React 상용 키트(무료/Pro)라서 Svelte로 다시 만들어야 하고, 코드로 가져올 때 무료/Pro를 확인한다.
- 정할 것: 2안을 바깥 틀로 확정할지, 캔들 색(지금은 상승 빨강 · 하락 파랑, `ui-review.md`는 "색은 등락을 뜻하지 않는다"), 1안의 근거 영역 고정을 2안에서도 지킬지.
- 시안이 요구하는 API 후보: 지표 시계열(워밍업 `null`), 구간 통계(측정 도구), 공통 기간 비교(`commonStart` · 표본 수), 분석 비용 추정.

**2026-12-20 진행 (커밋 전):**
- 백엔드 내부 구조를 [ARCHITECTURE §9](../ARCHITECTURE.md)로 정했다. 사용자 결정은 세 가지다.
  - 수집과 읽기를 나눈다.
  - 계좌를 지금부터 키로 둔다.
  - 관문은 `allowed` · `estimated` · `withheld`와 사유로 낸다.
- 단계 1 첫 조각을 만들었다.
  - `internal/domain`, `internal/classify`(규칙은 `rules.json`), `internal/analytics`(Rust 대조 기댓값 통과), `internal/marketdata/mock`(실패 시나리오 3개), `internal/app`, `GET /api/v1/portfolio`.
  - 모의 환율을 1400으로 바꿨다. 과제 A의 38,883,100원 · 70.58%가 테스트로 맞는다.
- 아직 남은 것:
  - (2026-12-22 해결) `app.Gate`의 규칙이 비어 있던 것.
  - (2026-12-22 해결) `GET /portfolio`가 매번 공급자를 부르던 것.
- 아래 단계 1 목록에서 아직 옮기지 않은 것:
  - IPS(목표 비중 · 괴리), 경고 3종, 월 적립금 배분, 기간 변화.
  - 수동 분류 저장소.
  - 스냅샷 저장. 5번 항목은 §9-2의 API 안으로 대체한다.
- §9-9의 2~5단계는 위 2026-12-22 항목에 적었다.

**단계 1 · 모의 포트폴리오** ([ARCHITECTURE §7](../ARCHITECTURE.md)):

1. 대조 기댓값을 먼저 Go 테스트로 옮긴다([이전 목록](port-inventory.md) §2).
   - 예: 국내 트랙 3,000,000.00, 미국 트랙 원화 환산 3,500,000.00, 전체 6,500,000.00, USD 실효 노출 84.62%.
   - 은행가 반올림(`RoundBank`)으로 맞춘다.
2. `internal/domain`에 트랙 · 자산군 · 통화 노출 · 자료 품질을 둔다. 결측은 `null`이고 실제 0원과 구분한다.
3. `internal/classify`를 만든다. 분류 규칙은 데이터 테이블로 두고 수동 지정이 먼저다. 분류는 읽을 때 적용하고 스냅샷은 바꾸지 않는다.
4. `internal/marketdata/mock`을 만든다. 모의 종목 8개와 현금 · 환율 실패 시나리오 3개를 옮긴다.
5. 스냅샷 · 포트폴리오 API를 만든다. 응답마다 `source`, `asOf`, `quality`를 붙인다. 서비스 계층 한 곳에서 자료 품질 관문을 적용한다.
6. 프론트에서는 `pnpm sync:api`를 돌린 뒤 보유 패널과 트랙 · 환노출 화면을 만든다. 금융 계산은 하지 않고 서식만 한다.

**아직 하지 않은 것**
- GitHub Actions CI(백엔드 `make verify`, 프론트 `pnpm verify`), `main` 브랜치 보호.
- WSL에서 실행해 보기.
- 원격 브랜치 `rewrite/go-svelte` 정리. 지금은 `main`과 같은 커밋이라 지워도 된다.
- 원래 Mac의 `target/` 폴더(6.9GB, Rust 빌드 결과). 사용자가 직접 지운다.
- 원래 Mac의 `data/mock/pbai.db`에 수동 확인 때 남긴 `manual-check` 레이아웃 행. 지워도 영향이 없다.
