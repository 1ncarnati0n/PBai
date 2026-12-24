# 작업 기록 · 다음 세션 인계

마지막 갱신: 2026-12-20. 새 세션은 이 문서와 [ARCHITECTURE.md](../ARCHITECTURE.md)부터 읽는다.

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
- **다음은 단계 1(모의 포트폴리오)이다.** §6에 첫 작업을 적었다.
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
- **WSL(Ubuntu 24.04)에서도 2026-12-20에 `make verify`와 `pnpm verify`(e2e 포함)를 통과했다.** sudo가 없으면 Go를 홈 아래(예: `~/.local/go`)에 풀고 PATH에 넣는다. Playwright 시스템 라이브러리는 따로 설치하지 않아도 됐다.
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
| Huma | 임베드한 구조체의 path 파라미터를 읽지 않는다(`putWorkspaceInput`에 필드를 반복해 적었다). chi 미들웨어가 내는 401은 Huma가 서식을 맞춰 주지 않으므로 `writeProblem`으로 같은 RFC 9457 모양을 만든다. 500 응답에는 내부 오류 문구가 `errors`에 들어간다(단일 사용자라 허용했지만 원격 배포 전에 다시 볼 것) |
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
> - 조사 완료(2026-12-20), 사용자 결정 대기: architecture-spine · quant-evidence · paleologo-notes · price-adjustment · ai-critique · judgment-record · practitioner-books-notes · afml-notes · factor-ml-notes · allocation-theory-notes · tutor-learning (`docs/research/README.md`). 결정이 나면 ARCHITECTURE §2 · §7 · §9와 CLAUDE.md를 한 번에 고친다.
> - 보고서 사이에서 바로잡은 것:
>   - 토스 OpenAPI 1.2.32에 `GET /api/v1/transactions`(BUY · SELL · DEPOSIT · WITHDRAWAL · DIVIDEND)가 있다(직접 확인). broker-apis.md에는 빠져 있다.
>   - 백테스트는 시도 횟수만이 아니라 모든 변형의 수익 시계열을 남겨야 한다(paleologo-notes가 quant-evidence A5를 고침).
>   - architecture-spine의 판단 일지 출처 일부(Kahneman 일지 권고, GJ Open 해소 기준 사전 고정, Mellers 수치)는 judgment-record에서 확인되지 않았다.
> - 실무서 4권(Hilpisch 3권, Karasan) 조사도 끝났다: `practitioner-books-notes.md`. 결과 숫자는 근거로 쓰지 않고, EWMA 변동성 · VaR 사후검증 · t+1 체결 · 단순 기준 비교를 가져온다.
> - **새 방향(사용자, 2026-12-20):** 에이전트가 개인 재무 자문만이 아니라 퀀트 투자와 금융수학을 **가르친다**(앱 안의 튜터 역할 + 개발하면서 배우기).
> - **멈췄던 조사 4건을 WSL2에서 다시 돌려 끝냈다 (2026-12-20). 사용자 결정 대기.** 책 4권(AFML · EAP · MLFI · Nagel)은 각 보고서 §2에 장별로 정독 / 훑음 / 안 읽음을 적었다. 본 세션이 직접 대조한 것: 보고서마다 핵심 인용 2~5개를 변환 텍스트에서(EAP · AFML · MLFI · Nagel), Bastani · Kestin 수치를 논문 전문 사본에서, Palomar 표 12.1 · §3.2 · §7.5.1을 온라인판에서, 기본 법칙 · 유효 관측 수 산술. 나머지 인용은 조사 에이전트의 확인이다.
>   - `afml-notes.md`: CPCV · 퍼징 · 엠바고는 모수를 적합하는 변형에만 쓰고, 고정 규칙 변형은 PBO로 본다. DSR · PBO · RAS 모두 T×N 수익 행렬이 필요하다(A5 보강). 기본 깎기는 RAS + Lo 구간, PSR/DSR은 펼침, PBO는 변형 10개 이상일 때. HRP는 가중치 기본값 기각 · 군집 표시 채택(책의 몬테카를로에 1/N 비교가 없다). 메타 라벨링은 범위 밖. 책(L8683, 본 세션 확인)의 C(16,8)=12,780은 12,870의 오기다(PBO 논문도 같다는 것은 조사 에이전트 보고).
>   - `factor-ml-notes.md`(EAP + MLFI · Grinold–Kahn): 보유 10~30종목으로 정렬 · Fama–MacBeth · ML 팩터 모형을 돌리는 것은 기각(`withheld`). 넓은 시장에서 추정하고 보유 종목은 노출만 읽는다. 20종목 · 연 1회 갱신 · IC 0.03 · TC 0.5(모두 가정값)면 IR≈0.067이고 t=2 검출에 약 890년. 종목 선정 연구 플랫폼으로 넓히는 것은 지금은 권하지 않는다.
>   - `allocation-theory-notes.md`(Nagel + Palomar 온라인판): 평균을 쓰는 MV(기각)와 공분산만 쓰는 위험 기반 배분(1/N · 역변동성 · ERC · 롱온리 최소분산, 참고 배분)을 나눈다. HRP는 보류(Palomar 표 12.1 샤프: HRP 0.91, 1/N 1.01, 역분산 1.04). 공분산은 통용 어림값 T≈10N, 반감기 63일이면 N≥19에서 `estimated`. 무작위 다중 백테스트는 종목 풀 자료가 생기기 전에는 `withheld`.
>   - `tutor-learning.md`: Bastani(도움 없는 시험 점수에서 제한 없는 GPT −0.054, 안전장치 튜터 −0.004 유의하지 않음, 대조군 평균 0.321), Kestin(AI 튜터 0.63 SD, 천장 보정 0.73~1.3, 지연 시험 없음). 튜터가 말하는 숫자는 관문을 통과한 Go 계산값에서만 온다. 학습 기록은 원시 시도 단위로 남긴다. 커리큘럼 초안이 있다.
>   - 강의 채택 주장(조사 에이전트가 확인, 본 세션은 직접 보지 않았다): FIU(AFML) · 베이징대(Nagel)는 원문 확인, EPFL FIN-607은 AFML이 아니라 EAP(요약기 경유), NYU · HKUST는 검색 요약, Stevens · 한국어판은 미확인.
>   - 보고서 사이에서 맞춘 것:
>     - HRP: afml-notes는 "가중치 기각 · 군집 표시 채택", allocation-theory-notes는 "보류"다. 둘을 합치면 **HRP 가중치는 기본값으로 두지 않는다.** 군집 표시(집중도 진단)를 넣을지는 사용자 결정이다.
>     - 검증 방식 충돌: AFML 12.2.1은 워크포워드가 쉽게 과적합된다고 하고, paleologo-notes §7(EQI)은 교차검증이 부적합하고 워크포워드가 기본이라고 한다. afml-notes는 "워크포워드 기본 + 시도 기록, CPCV는 모수를 적합하는 변형에만"으로 정리했다. 사용자 결정 대기.
>   - 남은 것: 각 보고서의 "미확인" 절. 노트가 이미 있는 6권(Paleologo 2권, Hilpisch 3권, Karasan)은 이때 다시 읽지 않았다(2026-12-21 2차 보강에서 읽음).
>   - 책 원본은 `docs/refBooks/`에 있고 git에서 뺐다(저작권). **새 컴퓨터로 직접 복사해야 한다.** 본문 텍스트는 `docs/research/tools/make-texts.sh <임시 폴더>`로 다시 만든다(저장소 밖에 쓴다. 책이 다른 곳에 있으면 `REFBOOKS=`). EPUB은 OPF spine 순서로 xhtml을 텍스트로 바꾸고(AFML · MLFI는 수식이 그림이라 `[img: …]`로 그림 경로를 남긴다), PDF는 pypdf 7.4.2로 쪽마다 `[p. N]`을 붙인다. 보고서의 줄 번호는 이 텍스트 기준이며, 같은 스크립트로 다시 만들면 줄 단위로 같다(2026-12-20 확인).
> - **2차 보강: 책 10권을 끝까지 다시 읽고, 2025년 이후 퀀트 경향을 조사했다 (2026-12-21). 사용자 결정 대기.**
>   - 범위: 1차가 잘라 읽거나 건너뛴 장을 조사 에이전트 15개가 끝까지 읽었다(이 밖에 동향 조사 2개와 튜터 원문 대조 1개, 모두 18개 · sonnet · medium). 책을 다룬 보고서마다 맨 앞에 "0-1. 2차 보강으로 바뀐 것"을, 끝에 "보강 —" 절을 붙였다. 1차 판정과 다르면 0-1 절을 따른다. 본 세션은 보강마다 근거 줄 3~6곳을 변환 텍스트나 원본 xhtml에서 직접 대조했고(각 0-1 절 끝에 목록), 어긋난 곳은 없었다. 해석 하나(MLFI 서문 L2080의 범위 선언)는 본 세션이 바로잡았다. 한계: AIF는 필터 없이 정독한 곳이 약 3,500줄이고, 그림과 책 코드 실행은 대부분 하지 않았다.
>   - 새 보고서 `quant-trends-2026.md`: 기존 판정을 뒤집은 자료는 없다. 새 관문 후보는 두 가지다. ① 시점 일치 자료와 미래 정보 차단을 DSR과 **별개의** 관문으로 둔다. ② 에이전트가 인용하는 숫자마다 기간 · 단위 · 기준 일치를 코드로 검사한다. 비용은 백테스트 엔진의 기본값으로 넣는다. LLM 수익 예측은 `withheld`.
>   - **바로잡음:** 토스 OpenAPI 1.2.32에 `/api/v1/stocks/all`과 상장폐지 항목(`DELISTED` · `delistDate`)이 있다(본 세션이 명세에서 확인). `factor-ml-notes` §3.3의 "항목 없음"은 누락이다. 다만 상장폐지 종목의 과거 일봉과 공시일이 있는 재무는 여전히 없다.
>   - 바뀌거나 새로 붙은 판정(자세한 것은 각 0-1 절):
>     - **반감기 정의:** EQI 안에서 K^h=½와 exp(−s/τ) 두 가지가 섞여 쓰인다(본 세션 확인). PBai는 `half_life`를 K^h=½로 명시한다(63일 → N_eff≈182, N≥19에서 `estimated`). 상관용 반감기는 변동성용보다 길게 따로 둔다.
>     - **팩터는 롱온리 수익원이 아니라 위험 · 특성 표시다.** 대형주 구간에서 가치 · 고유변동성 효과는 유의하지 않다. 모멘텀 롱 다리 비중은 EW 약 55%, VW 약 30~43%다(1차의 "대부분 패자 쪽"은 가중 방식을 섞은 비교였다). 일봉 계산 규칙(베타 12개월 · 최소 200일, 모멘텀 9/11개월, Amihud 최소 일수)을 채택한다.
>     - **검증 방식 충돌은 강조점의 차이다.** EQI도 완충 구간을 둔 CV와 "CV 후 워크포워드"를 쓴다. 위 "검증 방식 충돌" 항목의 paleologo-notes §7 요약은 1차 표현이 셌던 것이다. RAS 스누핑 항 √(2lnN/T)는 EQI 표 8.2로 확인했다.
>     - **APM 집중 한도 CPR²/N의 N은 후보 유니버스 크기**다. 손익분기 상한이지 권고값이 아니다. 시장 노출: 종목이 적고 샤프가 중간이면 노출을 두라는 것이 원문의 조건이다.
>     - **실무서 결과 다수가 단순 기준선을 못 넘는다**(다수 클래스, 매수보유, 항상 숏). 책 안 결함 목록은 학습 문항 소재로 쓴다. VaR 사후검증과 EWMA 기본값은 MLRisk가 근거가 아니다(이항분포 · Paleologo · RiskMetrics로 옮긴다). 일봉 유동성 지표(Amihud · Corwin–Schultz · Roll)는 MLRisk ch.7과 AFML ch.19에 있다.
>     - MLFI 식 12.1~12.3은 비음수 제약이 없어 롱온리가 아니다. 책의 DSR 구현은 Bailey–López de Prado 원문과 다르다. Ledoit–Wolf 축소 강도는 1/T²(Nagel 보강).
>     - 합성 자료(RLF GAN, MLRisk ch.10)는 무작위 다중 백테스트 · 합성 횡단면 실습에 쓸 수 없다.
>     - `tutor-learning.md`: Dunlosky 등급은 초록에 있다(높음: 인출 · 분산 연습). Barbieri의 I²≈94%는 예비 포스터 값이다. 확장 간격은 균등 간격보다 낫지 않다(Latimier). 자본시장법 제7조 제3항은 2024-08-14부터 "개별성 없는 조언" 문구이고, 양방향 유료 영업은 투자자문업이다(금융위 보도자료, 본 세션 확인). 1인 사용 도구는 해당 가능성이 낮다는 결론은 유지한다.
>   - 남은 것: 각 보고서 보강 절의 "남은 미확인"(그림, 책 코드 실행, 한국 비용 · 세금 · 팩터 시계열, 토스 · KIS 일봉의 거래대금 · 상장주식수 필드). 책 텍스트 재생성은 `docs/research/tools/make-texts.sh`(10권 모두, pymupdf로 PDF 쪽 그림은 `pdfpage.py`).
> - **제품 목표와 방법론 조사 (2026-12-24).** 사용자가 말한 목표: 개인 자산운용 시스템 + 투자 교육 + 책 · 최신 연구로 전략을 스스로 갱신. 손실 한도는 시스템이 관리한다(사용자 결정). 적극적 투자는 규칙으로 검증할 수 있는 전략만 본다(사용자 결정). 결과는 `docs/research/wealth-methods-2026.md`, 사용자 결정 대기는 그 문서의 "사용자가 정할 것".
> - **사용자 결정 (2026-12-21, 2차 보강 질문 6개에 대해):**
>   - 정함: ① `half_life`는 λ^h = ½로 정의하고 변동성용 · 상관용을 따로 둔다. ③ 시점 일치 관문과 숫자 인용의 기간 · 단위 · 기준 일치 검사를 관문 규칙에 넣는다. 둘 다 ARCHITECTURE §9-5에 적었다(§9-9 결정 4 · 5). 코드(`app.Gate` 규칙)는 아직 비어 있다.
>   - 실행: ⑥ 한국 투자자의 거래 비용 · 세금 조사 → `docs/research/trading-costs-kr.md`(조사 에이전트 2개, sonnet · medium). 핵심: 코스피 · 코스닥 주식 매도 0.20%(대통령령 제36001호로 2026-01-01 환원, 본 세션이 법령정보센터 원문 확인), KIS 국내 편도 약 1.8bp · 미국 0.25%(공식 수수료표 확인), 토스 미국 약 0.1% · 환전 정규 시간 약 5bp(검색 요약), SEC Fee 2026-04-04부터 0.206bp, 해외 양도세는 국내 · 국외 합산 250만 원 공제 후 22%를 연 단위로(국세청 확인). 비용은 날짜 붙은 설정 표로 둔다. 사용자 결정 대기: 주 증권사, 환전 비용을 붙일 자리, 세금 입력을 받을지.
>   - 보류(사용자가 아직 모르겠다고 함): ② 팩터 노출을 위험 · 특성 표시로만 보일지, ④ 백테스트 기본 검증을 워크포워드로 하고 CV는 완충 구간을 둔 형태로만 둘지, ⑤ 실무서의 책 안 결함 목록을 튜터 문항 소재로 쓸지.
> - 그 전까지 아래 "단계 1" 목록과 [이전 목록](port-inventory.md)은 **참고용**이다. port-inventory §7의 버그 목록은 반복하지 말아야 할 교훈으로 유지한다.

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
  - `app.Gate`는 §9-5 모양(세 상태와 사유)이지만 규칙이 비어 있어 모두 `withheld`로 막는다.
  - `GET /portfolio`는 매번 공급자를 부른다. §9-9 2단계에서 수집 · 저장 · 읽기로 바꾼다.
- 아래 단계 1 목록에서 아직 옮기지 않은 것:
  - IPS(목표 비중 · 괴리), 경고 3종, 월 적립금 배분, 기간 변화.
  - 수동 분류 저장소.
  - 스냅샷 저장. 5번 항목은 §9-2의 API 안으로 대체한다.
- 다음은 §9-9의 2~5단계다.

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
- 원격 브랜치 `rewrite/go-svelte` 정리. 지금은 `main`과 같은 커밋이라 지워도 된다.
- 원래 Mac의 `target/` 폴더(6.9GB, Rust 빌드 결과). 사용자가 직접 지운다.
- 원래 Mac의 `data/mock/pbai.db`에 수동 확인 때 남긴 `manual-check` 레이아웃 행. 지워도 영향이 없다.
