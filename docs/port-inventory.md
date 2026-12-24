# Rust → Go · Svelte 이전 목록

- 이 문서는 Rust 코드를 지우기 전에 남긴 도메인 규칙 · 공식 · 결정 · 함정의 목록이다.
- 모든 `파일:줄`은 태그 **`legacy-rust`**(커밋 `e14f896`) 기준이고, 경로는 `crates/` 아래다.
- 원문 보기: `git show legacy-rust:crates/pbai-core/src/analytics.rs`
- 금액 · 퀀트 계산을 옮길 때는 아래 대조 기댓값을 Go 테스트로 먼저 옮기고 구현한다.

## 포팅 때 태그에서 원문을 다시 읽을 곳

이 목록을 만든 조사는 아래 부분을 요약만 했거나 건너뛰었다. 옮길 때는 원문을 직접 읽는다.

- **토스 클라이언트** `pbai-toss/src/lib.rs`:
  - 토큰 발급과 만료 60초 전 갱신
  - 401 1회 재시도, 429 지수 백오프, 403 → IP 등록 안내
  - 전역 220ms 호출 간격
  - 현금 · 환율 실패를 0이 아닌 "빠짐" · 대체값으로 표시하는 경로
  - 토스가 1순위 공급자이므로 이 로직이 필요하다. 단, 새 구현은 그룹별 호출 제한, `Retry-After`, `nextBefore` 페이지네이션을 더해야 한다([broker-apis](research/broker-apis.md) §1).
- **`pbai-core/src/rebalance.rs` 140~400줄**: 종목별 배분 수식, 특히 부족분 점수 계산.
- **`pbai-toss/src/lib.rs` 400줄 이후**: 조사에서 읽지 않았다.

---

## 1. 트랙·분류 모델

**옮길 것**
- `Currency`는 KRW와 USD 두 가지다 (`pbai-core/src/domain.rs:11`).
- `Track`은 `krw_track`(Track A)과 `usd_direct_track`(Track B)이고, JSON은 snake_case다 (`domain.rs:28`). 새 설계의 "국내 트랙 / 미국 트랙"과 1:1로 대응한다.
- `AssetClass`는 6개다: `kr_equity`, `kr_listed_global_etf`, `krw_cash`, `us_equity`, `us_etf`, `usd_cash`. `track()`은 앞 3개를 A, 뒤 3개를 B로 매핑한다 (`domain.rs:51-86`).
- `FxExposure`는 4개다: `krw_pure`, `krw_hedged_global`, `krw_unhedged_global`, `usd_direct`. `is_usd_exposed()`는 UH와 USD 직접만 참이다 (`domain.rs:97-120`).
- `classify_holding` 규칙 (`classifier.rs:57-103`):
  1. 수동 override를 심볼 대소문자 무시로 먼저 찾아, 있으면 그대로 반환한다.
  2. 통화가 KRW이거나 심볼이 숫자 6자리면 한국 시장으로 본다.
  3. 한국 시장에서 이름에 운용사 접두(TIGER, KODEX, ACE, SOL, RISE, PLUS, HANARO, KIWOOM, KOSEF, KBSTAR, TIMEFOLIO, WOORI, ARIRANG, 13개)와 해외 키워드(미국, S&P, 나스닥, 금현물, 원유 등 26개)가 둘 다 있으면 `kr_listed_global_etf`다.
  4. 3번에 해당하고 이름에 `(H)` 또는 "헤지"가 있으면 `krw_hedged_global`, 없으면 `krw_unhedged_global`이다. 그 외 한국 종목은 `kr_equity`와 `krw_pure`다.
  5. 미국은 화이트리스트 티커 41개(`classifier.rs:46-50`)이거나 이름에 ETF/TRUST/INDEX/FUND가 있으면 `us_etf`, 아니면 `us_equity`다. 둘 다 `usd_direct`다.
- 통화 판정 우선순위는 명시 통화, 시장 국가, 숫자 6자리 심볼 순이다 (`pbai-toss/src/dto.rs:131-150`).
- 대조 테스트 (`classifier.rs:117-205`):
  - 005930 삼성전자는 KrEquity.
  - 360750 "TIGER 미국S&P500"은 UH.
  - 379810 "KODEX 미국나스닥100(H)"는 H.
  - 144600 "KODEX 은선물(H)"는 H.
  - NVDA는 UsEquity.
  - VOO, AGQ, BITX는 UsEtf.
  - 069500은 override하면 KrEquity.

**버릴 것**
- 휴리스틱을 코드에 박는 방식은 버린다. 이름 포함 검사는 "KODEX 200"처럼 키워드가 없는 국내 ETF를 놓치고, 새 운용사에 대응하지 못한다. 규칙은 데이터 테이블(설정 파일)로 빼고 override 우선순위만 유지한다.
- 한투 API가 해외주식 상품 유형 필드를 주면 이름 휴리스틱보다 우선하게 한다.

---

## 2. 계산 규칙

공통 사항은 이렇다.
- 금액과 비중은 Decimal로 계산하고, 소수 둘째 자리 반올림(`round_dp(2)`)을 쓴다.
- 분모가 0 이하면 `pct`는 0을 돌려준다 (`analytics.rs:676-682`).
- 함정: `rust_decimal`의 `round_dp`는 은행가 반올림(banker's rounding)이다. Go에서 `shopspring/decimal`의 `Round`는 half-up이라 경계값에서 결과가 달라진다. 대조 테스트 전에 기준을 하나로 정해야 한다.

### 2-1. analytics.rs (938줄)

**자료 품질 (`DataQuality`, `analytics.rs:104-203`)**
- 필드는 `source`, `missing_cash[]`, `duplicate_cash[]`, `totals_complete`, `fx_source`, `fx_estimated`다.
- `is_complete()`는 현금이 완전하고 환율이 추정이 아닐 때만 참이다.
- 현금은 통화별로 항목이 0개면 Missing, 1개면 Known, 2개 이상이면 Duplicate다. 실제 0원은 `Known(0)`이고 누락과 구분한다 (`domain.rs:169-188`, `317-324`).
- 환율 출처는 `Fetched`, `ConfigFallback`, `Unknown`이다. `Unknown`은 과거 행이고 "조회 안 됨"으로 취급한다 (`domain.rs:216-240`).
- 환율이 0 이하면 1400으로 대체하고 `ConfigFallback`으로 표시한다 (`analytics.rs:238-244`). 대조 테스트는 `non_positive_fx_replaced_by_1400…`이다.
- `notices()`는 한국어 한 줄씩이다. CLI와 AI 프롬프트가 이 문장을 똑같이 쓴다.

**총액 계산 (`analytics.rs:233-440`)**
- 트랙 A 총액은 국내 보유 평가액에 원화 현금을 더한 값이다.
- 트랙 B 총액은 (미국 보유 평가액 + 달러 현금)에 환율을 곱한 값이다.
- 현금이 없으면 그 항목을 뺀 부분합을 쓰고 `totals_complete=false`로 표시한다. 누락된 현금 관련 필드는 모두 `None`(null)이다.
- 지역 노출은 `kr_underlying`(국내주식만)과 `global_underlying`(국내상장 해외ETF, 미국주식, 미국ETF)으로 나눈다 (`analytics.rs:289-297`).
- 통화 노출은 `is_usd_exposed`인 평가액을 USD 실효로 합산한다 (`analytics.rs:299-303`).
- 보유 종목은 평가액 내림차순으로 정렬한다.

**경고 규칙 (`analytics.rs:437-500`)**
- 현금이 누락되었거나 중복이면 조기 return한다. 이때 적립금 제안, 기간 변화, 비중·현금·괴리 경고를 모두 생략하고 "보류" 문구만 남긴다.
- 환율이 추정이면 적립금 제안과 기간 변화를 보류한다. 비중 경고는 유지하되 문장 끝에 " (추정 환율)"을 붙인다.
- 경고 3종:
  - 단일 종목 비중이 `max_single_holding_pct`를 초과.
  - 현금 비중이 `min_total_cash_pct` 미만.
  - 트랙 A의 괴리 절댓값이 5%p 이상.

**월 적립금 배분 (`compute_contribution_guidance`, `analytics.rs:558-608`)**
1. 트랙 A 몫의 시작값은 IPS의 목표 A 비중이다.
2. 괴리 보정은 (B 괴리 − A 괴리) / 2이고, ±25%p로 제한한다.
3. 환율 보정은 환율이 상단 기준 이상이면 A에 +15%p, 하단 기준 이하이면 −15%p(B 우대)다. 중립 구간은 0이다.
4. A 몫은 0~100으로 제한한다.
5. A 금액 = `monthly × share / 100`을 1000원 단위로 반올림한다. B 금액은 월 적립금에서 A를 뺀 나머지다.
- 이 배분은 `quality.is_complete()`일 때만 계산한다. 아니면 `None`이다.

**기간 변화 (`analytics.rs:618-656`)**
- 현재와 직전 스냅샷이 둘 다 `is_complete()`일 때만 계산한다.
- 직전 스냅샷의 환율로 직전 총액을 따로 환산한다. 변화량은 총액 변화와 환율 변화를 따로 낸다.
- 대조 테스트: 같은 두 스냅샷이면 delta가 0이다. 직전 환율 출처가 Unknown이나 Fallback이면 비교 불가다.

**대조 기댓값 (`analytics.rs:788-806`)**
- 샘플은 삼성전자 75만 원, TIGER 미국S&P500 200만 원, VOO 2000달러, 원화 현금 25만 원, 달러 현금 500달러, 환율 1400이다.
- 트랙 A 총액은 3,000,000.00, 트랙 B 달러는 2500.00, 트랙 B 원화는 3,500,000.00, 전체는 6,500,000.00이다.
- USD 실효 노출은 84.62%, 원화 실효는 15.38%다.
- 현금이 누락된 경우(`809-840`): 부분합 총액이 5,800,000.00, `contribution_guidance=None`, `period_change=None`이다.

### 2-2. rebalance.rs (764줄) — Cash-First 시뮬레이터

- 입력: 신규 현금, 초과현금 사용 여부, 모드(`CashOnly` / `CashFirstWithTrim`), 수수료(KRW 1.5bp, USD 10bp), 환전 스프레드 15bp (`rebalance.rs:67-76`).
- 현금이 누락되었으면 계획을 만들지 않고 `Err(RebalanceWithheld)`를 돌려준다 (`rebalance.rs:162-182`).
- 환율이 추정이면 계획은 만들되 "저장하지 않습니다" 노트를 붙인다. 저장은 `Fetched`일 때만 허용한다.
- 현금 하한 = `v_post × min_total_cash_pct`다. 초과현금 = `max(현금 − 하한, 0)`이고, `use_excess_cash`가 켜졌을 때만 쓴다.
- Trim 모드에서는 종목 한도(`v_post × max_single_holding_pct`)를 넘는 부분을 정수 주수 내림(`trunc`)으로 줄이고, 수수료를 뺀 순현금을 배분 가능 금액에 더한다.
- 트랙별 목표 금액 = `v_post × (100 − 최소현금%)/100 × 트랙 목표%`다. 부족분 = 목표 − 트랙 현재 투자액이다.
- 환율이 하단 기준 이하면 B 부족분에 ×1.20, 상단 기준 이상이면 A 부족분에 ×1.20을 곱한다. 단 두 트랙 모두 부족분이 양수일 때만 적용한다.
- 부족분 비율로 배분하고, 둘 다 초과 상태이면 IPS 목표 비율로 배분한다.
- 종목별 매수는 종목 한도까지의 여유, 자산군 목표 대비 갭, 그리고 마지막 종목에 잔액 몰아주기 순서로 정한다. USD 종목은 환율을 곱해 정수 주수로 맞춘다.
- 결과 지표에는 전후 트랙 비중, 현금 비중, 그리고 L1 괴리(|A 괴리|+|B 괴리|)가 들어 있다.
- 대조 테스트 (`rebalance.rs:643-764`):
  - CashOnly는 trim이 0이고, 전부 Buy이며, L1 괴리가 줄어든다.
  - 최소 현금 10%로 초과현금을 쓰면 `after_cash_pct >= 9.5`다.
  - 현금이 누락되면 Err이고 사유에 "USD 현금 빠짐"이 들어간다.
  - 환율이 대체값이면 노트에 "추정 환율 기준 계획"이 있다.

### 2-3. quant.rs (664줄)

- 상수는 연 252거래일이다. 무위험수익률 기본값은 3.5%다 (`quant.rs:10`, `243-250`).
- 일봉 정규화는 timestamp 앞 10자(날짜)를 키로 해서, 중복 날짜는 뒤의 값이 덮고, 종가가 0 이하이면 제외하고 오름차순으로 정렬한다. 일간 수익률은 단순수익률이다 (`quant.rs:63-79`).
- 시리즈 통계 (`quant.rs:129-213`):
  - 연환산 수익률 = 누적수익^(252/n) − 1.
  - 변동성 = 표본표준편차(n−1) × √252.
  - Sharpe = (수익률 − rf) / 변동성.
  - Sortino는 0 아래 수익률만 쓴 하방편차를 쓴다.
  - MDD는 자산곡선 기준이다.
  - VaR95 = 하위 5% 분위(`tail_count = ceil(0.05n)`, 최소 1)의 손실이고, CVaR95는 그 꼬리의 평균 손실이다.
- 포트폴리오: 현재 평가액 비중을 과거 수익률에 고정 적용한다. 날짜별로 데이터가 있는 종목만 가중치를 재정규화한다. Calmar = 연환산 수익률 / |MDD|다.
- 집중도: HHI = Σ(비중%)²이고, 유효 종목 수 = 10000 / HHI다.
- 분산비율(DR) = (가중평균 개별 변동성) / (포트폴리오 변동성)이다.
- 상관계수: 날짜가 겹치는 구간의 피어슨 상관계수이고, 겹치는 날이 2개 미만이면 0이다. 평균, 최고 쌍, 최저 쌍도 낸다.
- 경고 (`quant.rs:437-478`):
  - 현금이 누락되어 있으면 원화 VaR 금액이 불완전하다는 경고.
  - 환율이 추정이면 추정값이라는 경고.
  - 최고 상관계수가 0.85 이상이면 고상관 경고.
  - 유효 종목 수가 4 미만이면 집중도 경고.
  - MDD가 −20% 이하이면 낙폭 경고.
  - 정렬 일수가 0이면 데이터 부족 경고.
- 대조 테스트 (`quant.rs:582-664`):
  - 같은 가격열 2개: 상관 1.000이고 "고상관 중복 위험" 경고가 나온다.
  - 음의 상관 2개: 상관 < −0.5, DR > 1, HHI = 5000, 유효 종목 수 = 2.00, `cvar >= var`다.
  - 봉이 없으면 aligned_days=0이고 경고가 있다.
- 주의: 미국 종목 수익률은 달러 종가 기준이다. 환율 변동은 수익률에 들어가지 않는다. 원화 투자자 관점에서는 의도와 어긋나는 한계다.

### 2-4. backtest.rs (522줄)

- 입력은 초기 자본, 월 적립금, 목표 비중 맵, 스케줄(BuyAndHold, Monthly=21거래일, Quarterly=63거래일, ThresholdPct), 수수료 bp, rf다 (`backtest.rs:36-44`).
- 대상 종목의 공통 날짜만 쓴다(교집합). 공통 날짜가 2개 미만이면 `None`이다 (`backtest.rs:118-165`).
- 일별 시간가중수익(TWR)은 적립금 유입 직전 자산 기준으로 계산한다.
- 적립금은 21거래일마다 목표 비중대로 넣는다.
- 리밸런싱 편도 회전금액 = 0.5 × Σ|목표 − 현재|이고, 1원 이하이면 건너뛴다. 수수료는 회전금액에 수수료율을 곱한 값이다.
- Sharpe, Sortino, Calmar는 CAGR 기준이다.
- 저장·입력 규칙: 출처(LIVE/MOCK)가 없거나 환율이 Fetched가 아니면 저장하지 않는다 (`save_blocker`, `backtest.rs:95`). 프롬프트에 쓸 때도 같은 출처와 Fetched 조건이다 (`usable_as_input_for`, `backtest.rs:111`).
- 대조 테스트 (`backtest.rs:487-522`): 50일 동안 평평한 가격에 월 100만 원씩 적립하면 총납입 12,000,000, 최종자산 12,000,000, 총수익 0%(TWR), 변동성 0이다.
- 불일치 한 건: 적립금이 0이면 `최종/납입 − 1`을, 있으면 TWR을 쓴다 (`backtest.rs:312-316`). 수수료가 있을 때 두 정의가 갈라진다.

### 2-5. technicals.rs (186줄)

- MA20과 MA60은 종가 단순평균이고, 봉 수가 모자라면 `None`이다.
- RSI(14)는 와일더 평활이다 (`technicals.rs:77-117`). 봉이 15개 이하이면 `None`이다.
- 변동성 20일은 21개 종가가 필요하고, 표본표준편차에 √252와 100을 곱한다.
- 기간 고점은 high의 최댓값이다. 고점 대비 낙폭 = (종가 − 고점)/고점 × 100이다.
- RSI 평균손실이 0일 때 평균이익도 0이면 50, 아니면 100이다 (`technicals.rs:103-109`). 사용자가 말한 "횡보 시 50 vs 100 불일치"는 이 분기를 가리키는 것으로 보인다. 앱 안에 두 번째 RSI 구현은 grep으로 못 찾았다. 확정하지는 못했다.
- 대조 테스트 (`technicals.rs:150-186`): 100..=124에 120을 붙인 26봉이면 MA60은 `None`, 20일 변동성은 `Some`, `50 < RSI <= 100`, 낙폭은 음수다.

### 2-6. progress.rs (467줄)

- 파이프라인 종류는 4개다: 계좌조회, 전략분석, AI어드바이저, 모델조회 (`progress.rs:11-27`).
- 단계 상태는 5개다: Pending, Running, Completed, Skipped, Failed.
- 진행률은 `(idx + intra)/total × 100`을 반올림하고 0~100으로 제한한다 (`progress.rs:340-343`).
- 대조 테스트(`progress.rs:372`): 건너뛴 단계가 Skipped로 남고, 마지막 이벤트는 100%이며 finished다.

**버릴 것 (2번 전체)**
- `ProcessTracker`의 훅 구조는 gpui 앱용이다. Go에서는 SSE 이벤트나 단계 목록 상태만 남긴다.
- `f64`와 `Decimal`을 섞는 방식은 정리한다. 금융 값은 Decimal로, 통계 값은 float64로 영역을 나눈다.

---

## 3. IPS(지금 이름은 투자 원칙)

**옮길 것** (`domain.rs:346-385`)
- 필드:
  - 목표 트랙 비중: A 50, B 50.
  - 트랙 내 자산군 비중: 국내주식 30, 국내상장 해외ETF 60, 원화현금 10, 미국주식 40, 미국ETF 50, 달러현금 10.
  - `max_single_holding_pct` 20.
  - `min_total_cash_pct` 5.
  - `monthly_contribution_krw` 1,000,000.
  - `fx_high_threshold_krw` 1450, `fx_low_threshold_krw` 1300.
  - `investment_thesis` 문자열 (기본 문구는 `domain.rs:380-381`).
- 환율 기준선의 쓰임:
  - 높으면 트랙 A를 우대한다.
  - 낮으면 트랙 B를 우대한다.
  - 중립 구간은 괴리 보정만 한다.
  - 우대 폭은 적립금 배분에서 ±15%p, 리밸런싱에서 부족분 ×1.20이다.
- 대조 테스트: 괴리 보정 ±25%p 상한 (`analytics.rs:571-574`).
- UI의 트랙 목표 조정은 A 목표를 0~100으로 제한하고 B는 `100 − A`로 맞춘다 (`state.rs:2312-2320`).

**버릴 것**
- 저장 시 검증이 없다. 합계가 100인지, 음수인지, high가 low보다 큰지 검사하는 코드를 못 찾았다. Go에서는 저장 때 검증을 넣어야 한다.

---

## 4. AI 에이전트

**옮길 것**

**계층형 전략**
- 주기는 4개다 (`StrategyHorizon`, `domain.rs:387-442`):
  - 상위 주기: 일간은 분기, 월간, 주간을 받고, 주간은 분기와 월간, 월간은 분기를 받고, 분기는 없다.
  - `period_key`: 일간 `YYYY-MM-DD`, 주간 `YYYY-Www`(ISO 주), 월간 `YYYY-MM`, 분기 `YYYY-Qn`.
- 실행 시 각 상위 주기의 최신 리포트와 같은 주기의 직전 리포트를 불러와 프롬프트에 넣는다 (`state.rs:1913-1920`).

**역할과 모델 프리셋**
- 역할 6개 (`domain.rs:552-619`): 분기CIO, 월간 자산배분가, 주간 리스크매니저, 일간 데스크, 어드바이저 챗, 서브에이전트(분류·요약).
- 프리셋 3개 (`domain.rs:834-1067`). Go 쪽 설정에서 모델 ID는 바뀔 수 있으니 구조만 옮긴다.
  - Max: 분기, 월간, 주간은 opus, 일간과 챗과 서브는 sonnet이다. 노력 수준은 분기와 월간이 High, 주간과 일간과 서브가 Medium, 챗이 Low다.
  - Balanced: 분기와 월간이 opus(High), 주간과 일간이 sonnet(Medium), 챗이 sonnet(Low), 서브가 haiku(Low)다.
  - Saver: 분기와 월간은 sonnet(Medium), 나머지는 haiku(Low)이고, 서브는 GPT 소형이 있으면 그것을 쓴다.
- `max_tokens`는 기본 4096이고 일부 역할은 2048이나 1536이다 (`domain.rs:912-978`).
- 모델 ID에 "claude"가 들어 있으면 Anthropic, 아니면 OpenAI로 추정한다. 서브에이전트 모델은 빈 값과 "gemini"를 거부한다 (`domain.rs:711-733`).
- `effort`가 Medium이면 `output_config.effort`를 보내지 않는다. 400 오류에 "output_config"나 "effort"가 들어 있으면 effort 없이 재시도한다 (`client.rs:247-265`).
- 타임아웃은 180초이고, 스트리밍(SSE)으로 받는다.

**프롬프트 구조** (`prompt.rs`)
- 시스템 프롬프트 (`prompt.rs:21-62`): PB 페르소나, 2-Track 설명, 읽기 전용 원칙, "수치는 제공된 엔진 결과만 인용" 원칙, 상위 전략 정합성, 국내상장 해외ETF는 UH/H로 보라는 지시, 그리고 JSON 스키마다.
- 사용자 프롬프트 섹션 순서 (`prompt.rs:88-225`):
  1. 자료 품질
  2. 요청 주기
  3. 주기별 지침 (`prompt.rs:306-340`)
  4. 상위 전략 (없으면 "아직 없음" 문구)
  5. 직전 동일 주기 리포트
  6. 사용자 메모
  7. 서브에이전트 브리프
  8. IPS(JSON)
  9. 정량 분석(JSON)
  10. 퀀트 리스크 요약과 JSON
  11. 리밸런싱 요약과 JSON
- `data_quality_section` (`prompt.rs:64-86`): 알림이 없으면 섹션 자체를 만들지 않는다. 현금이 불완전하면 "null을 0으로 보지 말 것, 그 현금을 쓰는 제안 금지, 총액은 불완전값"을 넣는다. 환율이 추정이면 "원화 환산은 추정으로 밝힐 것, 확정 계획 금지"를 넣는다.
- 어드바이저 시스템 프롬프트 (`prompt.rs:230-300`): IPS, 자료 품질, 분석, 퀀트, 리밸런싱, 최근 백테스트, 활성 리포트의 요약과 환율 가이드, 기준 시각 순서다.
- 메모리 블록 (`state.rs:1488-1512`): `enabled`인 메모리만 "제목 (카테고리 [심볼])"로 넣고, 총 4000자를 넘으면 그 뒤 항목을 조용히 버린다.

**응답 JSON 스키마** (`prompt.rs:42-60`, 파서 `parser.rs`)
- 최상위 키: `summary`, `integrated_analysis`, `track_a_analysis`, `track_b_analysis`, `fx_guidance`, `risk_alerts[]`, `actions[]`.
- `actions[]` 항목: `track`(`krw_track`, `usd_direct_track`, null), `symbol`, `action_kind`(`buy`, `sell`, `rebalance`, `hold`, `fx_convert`, `watch`), `suggested_amount_krw`, `suggested_amount_usd`, `rationale`, `priority`(`high`, `medium`, `low`).
- 파서 규칙:
  - 먼저 ` ```json ` 블록을 찾고, 없으면 첫 `{`부터 마지막 `}`까지를 시도한다.
  - JSON이 실패하거나 없으면 원문 전체를 `integrated_analysis`에 넣는 폴백 리포트를 만들고, 경고를 `risk_alerts`에 넣는다. 응답은 버리지 않는다.
  - `track`은 `krw_track`, `track_a`, `a`나 `usd_direct_track`, `track_b`, `b`로 받는다. 알 수 없으면 null이다.
  - `action_kind`가 알 수 없으면 `watch`, `priority`가 알 수 없으면 `medium`이다.
  - `summary`가 비면 원문 앞 2줄을 쓴다.
  - 액션은 항상 `status=pending`이다.
- 대조 테스트는 `parser.rs:188-245`다.
- 사이드패널의 Task 모드는 액션을 ` ```pbai-actions ` 블록(배열이거나 `{actions:[…]}`)에 담는다. 없으면 ` ```json `도 본다. 블록은 본문에서 떼어내고, 수치는 문자열이나 숫자 모두 받는다 (`agent_ux.rs:278-330`, `state.rs:3724-3730`).

**서브에이전트 (사전분석)** (`subagent.rs:31-190`)
- 시스템 프롬프트: 정량 리스크 사전분석가이고, 10~15줄 분량이다. 포함 항목은 트랙 괴리, 고상관 쌍, VaR Top3, UH/H와 미국 ETF 중복, 리밸런싱 우선순위, 핵심 질문 3가지다.
- 사용자 프롬프트는 자료 품질, 주기, IPS, 분석, 퀀트, 리밸런싱 순서다.
- 프로바이더 폴백: 선택한 쪽 키가 없으면 다른 쪽으로 대체한다. Claude가 대체될 때의 기본 모델은 `claude-haiku-5-5`이고, 대체 사실을 `used_fallback`으로 기록한다.
- OpenAI 모델은 `gpt-`나 `o1/o3/o4` 접두이면서 embedding, whisper, tts, image, search 등 10개 키워드가 없는 것만 채팅 모델로 본다 (`subagent.rs:393-420`).

**슬래시 명령** (`agent_ux.rs:42-84`): `/daily`, `/weekly`, `/monthly`, `/quarterly`, `/rebalance`, `/check-fx`, `/compare`, `/clear`. `/compare`는 인자를 대문자로 바꾸고 `@`를 뗀다.

**멘션** (`agent_ux.rs:188-212`): `@ips`, `@rebalance`·`@리밸런싱`, `@quant`·`@퀀트`·`@리스크`, `@memory`·`@메모리`·`@투자메모리`, `@daily`·`@일간`·`@일간전략`(주간, 월간, 분기도 동일 패턴), 그리고 보유 종목 심볼이다. 같은 칩은 한 번만 넣는다. 사이드패널은 `Chat`과 `Task` 모드, 화면별(`per_view`)과 공유(`shared`) 스레드를 구분한다.

**버릴 것**
- "Rust 정량 엔진" 같은 문구는 Go 서버로 바꾼다.
- 토스증권 앱·WTS 문구는 한투 연동이 생기면 공급자 중립으로 바꾼다.
- 시스템 프롬프트에 박혀 있는 수치 인용 원칙은 코드에서 교차 검증하지 않는다. 즉 모델이 낸 금액이 엔진 값과 같은지 확인하는 로직이 없다. Go에서는 액션 금액을 엔진 값으로 검증하는 단계를 두는 게 좋다.
- `gpui` 전용 상태 코드(`state.rs` 3,700줄)는 통째로 버린다. 규칙만 위 항목에서 가져간다.

---

## 5. 저장 스키마 (`pbai-storage/src/lib.rs:78-226`)

**옮길 것: 테이블 14개와 역할**

| 테이블 | 역할 |
|---|---|
| `portfolio_snapshots` | 계좌 스냅샷. `payload_json`에 전체가 들어 있고 출처는 JSON 안(`$.source`)에만 있다. 요약 컬럼(total, track_a, track_b)은 읽는 곳이 없다 |
| `ips_policies`, `agent_routing_policies`, `ui_preferences` | 단일 행 설정 (`id=1` CHECK) |
| `asset_overrides` | 심볼 기준 수동 분류 |
| `strategy_reports` | 리포트 본문과 원문 |
| `strategy_actions` | 액션. `report_id`는 CASCADE 외래키, 상태는 pending/completed/skipped |
| `watchlist_items` | 관심 종목 |
| `rebalance_plans` | 리밸런싱 계획. 환율이 Fetched일 때만 저장 |
| `backtest_runs` | 백테스트. 출처와 환율 조건이 있어야 저장 |
| `agent_task_runs` | 파이프라인 실행 기록 |
| `investment_memories` | 메모리. `slug`가 UNIQUE |
| `advisor_threads` | 대화 스레드 JSON |

- 출처 규칙: 스냅샷은 `source`가 없으면 저장을 거부한다 (`lib.rs:236-243`). 조회는 항상 출처를 지정한다. LIVE 조회는 MOCK을 반환하지 않고, 출처 없는 과거 행은 어느 쪽에도 안 나온다 (`lib.rs:281-358`).
- "비교 기준 스냅샷"은 같은 출처에서 `is_complete()`인 것 중 최신이다. 최신 500건까지만 훑는다 (`lib.rs:49`, `304-326`).
- 금액은 TEXT(십진 문자열)로 저장한다. 현금 누락은 `cash` 배열에서 항목이 빠진 모양으로 표현한다.
- 메모리 구조 (`domain.rs:1436-1550`): 카테고리는 principles, thesis, journal, custom 4개다. 필드는 id, slug, title, category, symbol(선택), content_md, enabled, updated_at이다. 비어 있을 때 기본 시드 3건(principles, thesis, journal)을 만든다. slug 정리 규칙은 ASCII 영숫자를 소문자로 바꾸고, `-`, `_`, 공백, 비ASCII는 `-` 하나로 합치고, 앞뒤 `-`를 자른다. 결과가 비면 `note-xxxxxxxx`다.

**버릴 것**
- SQLite 자체를 버리자는 뜻은 아니다. 다음 설계 결함은 반복하지 말아야 한다.
  - 사이드패널 액션을 담으려고 `horizon='sidepanel_task'`인 가짜 리포트 행을 만들고 `list_reports`에서 제외한다 (`lib.rs:555`, `614-625`). 액션 테이블을 리포트와 분리해서 설계한다.
  - `strategy_actions.track`에 JSON 직렬화 결과를 그대로 저장한다 (`lib.rs:522`). 따옴표가 붙은 문자열이 들어간다. 평문 enum으로 저장한다.
  - 출처를 JSON 안에만 두면 `json_extract`로 풀 스캔한다. 컬럼과 인덱스로 올린다.
  - 요약 컬럼은 쓰이지 않으니 만들지 않는다.
- `.md` 파일 동기화는 DB를 단일 원본으로 두고, 파일 동기화를 둘 거면 방향과 충돌 규칙을 명시한다.

---

## 6. 모의 데이터 (`pbai-toss/src/lib.rs:440-668`)

**옮길 것**
- 모의 종목 8개 (`lib.rs:566-575`):

| 심볼 | 이름 | 통화 | 수량 | 평단 | 현재가 |
|---|---|---|---|---|---|
| 005930 | 삼성전자 | KRW | 45 | 68000 | 73500 |
| 000660 | SK하이닉스 | KRW | 12 | 175000 | 198000 |
| 360750 | TIGER 미국S&P500 | KRW | 320 | 18200 | 20650 |
| 379810 | KODEX 미국나스닥100(H) | KRW | 140 | 14900 | 16100 |
| VOO | Vanguard S&P 500 ETF | USD | 10 | 480.00 | 542.50 |
| QQQM | Invesco NASDAQ 100 ETF | USD | 14 | 192.00 | 214.00 |
| NVDA | NVIDIA Corporation | USD | 18 | 118.00 | 139.50 |
| MSFT | Microsoft Corporation | USD | 4 | 410.00 | 438.00 |

- 현금은 원화 3,500,000, 달러 2,200.00이다. 환율은 생성자 인자로 받는다. 계좌 번호는 "1234***8901"이고 `account_seq`는 1이다.
- 실패 시뮬레이션: `with_cash_lookup_failure(통화)`로 현금 누락, `with_cash(통화, 0)`으로 실제 0원, `with_fx_lookup_failure()`로 환율 대체 경로를 재현한다. 이 시나리오 3개가 자료 품질 로직의 회귀 테스트 입력이다.
- 일봉 생성 (`lib.rs:610-668`): 심볼 문자열의 바이트로 시드(`fold(17, acc*31 + b)`)를 만든다. 한국 종목은 기준가 70,000원, 그 외는 220달러다. 기준가에 시드로 정한 0.85~1.14 배율을 곱한다. 일별 수익률은 `0.0012 + sin(i*0.25 + seed%19)*0.018`이다. 고가와 저가는 심지에 시드 의존 폭을 더하고, 거래량은 120,000~570,000 범위다. 최대 180봉이고 최신순으로 반환한다.
- 환율 응답 검증: 500~5000 범위의 값만 인정하고, 통화 쌍이 다르면 무효 처리한다 (`dto.rs:216-218`, `229-256`). 대조 테스트는 `dto.rs:352-377`이다.
- 수익률은 소수 비율로 오므로 100을 곱해 퍼센트로 만든다 (`lib.rs:419`). 한투 API 필드 단위를 반드시 확인해야 한다.

**버릴 것**
- 목업이 LIVE와 같은 응답 처리 경로(`fx_rate_from_response`, `fetched_cash`)를 쓰는 구조는 좋다. 이 방식은 유지하되 Toss DTO 자체는 버린다.

---

## 7. 알려진 버그와 함정

사용자가 준 목록을 코드로 확인한 결과다.

| 항목 | 확인 결과 |
|---|---|
| 앱 전략 분석에 자료 품질 차단 없음 | 확인됨. 앱의 `run_strategy_analysis`(`state.rs:1904~`)는 Claude 키만 검사하고 `is_complete()`를 보지 않는다. CLI는 `main.rs:688-693`에서 불완전하면 모델 호출 전에 중단한다 |
| 일봉 응답 출처 미검증 | 확인됨. `get_candles`는 심볼만 받고 출처와 통화를 응답에서 검증하지 않는다. MOCK 캔들과 LIVE 캔들이 섞일 수 있다. 앱의 일괄 수집은 빈 응답만 거른다 (`state.rs:2483-2486`) |
| 분류 변경 시 스냅샷 덮어쓰기 | 확인됨. `state.rs:2300-2302`에서 override를 저장한 뒤 `save_snapshot(snap)`을 부른다. `save_snapshot`은 `INSERT OR REPLACE`이고 같은 `id`를 쓴다 (`lib.rs:236-278`). 과거 분류가 바뀌어 비교 기준이 오염된다 |
| 읽을 때 메모 `.md` 덮어쓰기 | 확인됨. 새로고침 경로에서 `sync_memories_to_disk()`가 DB를 파일에 쓴다 (`state.rs:812`, `1229-1240`). 사용자가 디스크에서 고친 `.md`를 먼저 불러오지 않으면 사라진다. `reload_memories_from_disk`는 별도의 수동 호출이다 (`state.rs:1243-1271`) |
| 스키마 버전 없음 | 확인됨. `CREATE TABLE IF NOT EXISTS`뿐이고 `user_version`이나 마이그레이션이 없다. 컬럼이 추가되면 기존 DB가 갱신되지 않는다. 과거 행은 serde 기본값(`Unknown`, `None`)으로 읽는다 |
| RSI 횡보 시 50 vs 100 | 부분 확인. `technicals.rs:103-109`에서 평균 손실이 0이면, 이익도 0이면 50이고 아니면 100이다. 다른 RSI 구현은 못 찾았다 |

사용자가 말하지 않았지만 추가로 발견한 것:
- **Decimal 반올림**: 앞서 적은 은행가 반올림 차이다.
- **퀀트 환율 미반영**: 미국 종목 수익률에 환율이 빠져 있다 (2-3절).
- **백테스트 총수익 정의 이중화**: 2-4절.
- **IPS 저장 검증 없음**: 3절.
- **메모리 4000자 절단**: 초과분이 조용히 사라진다 (4절).
- **같은 `period_key` 리포트 누적**: `strategy_reports.id`만 PK이고 `period_key`는 유일 제약이 없다. 같은 날 여러 번 돌리면 같은 주기의 리포트가 여러 개 쌓이고, 조회는 `created_at` 최신을 쓴다.
- **액션 금액 검증 없음**: 모델이 낸 `suggested_amount_*`가 엔진 값과 일치하는지 확인하지 않는다.
- **분류가 스냅샷에 고정**: 분류는 캡처 시점에 `Holding`에 박힌다. override를 바꿔도 이미 저장된 스냅샷은 그대로이고, 위의 덮어쓰기 버그는 이 구조에서 나온다.

---

## 못 본 곳과 위험
- 전체 파일은 읽지 않았다. 앱 화면 코드(`views/*`, 약 7,000줄), `charts.rs`, 설정 화면, CLI 명령 세부, `LiveTossClient`의 토큰·재시도·속도 제한 로직은 훑지 않았다. UI 계열은 의도적으로 제외했다. 토큰·재시도는 공급자가 바뀌면 의미가 없어서다.
- `rebalance.rs` 140~400줄은 규칙 요약만 했다. 종목별 배분의 정확한 수식(특히 부족분 점수 계산)은 포팅 때 원문을 다시 읽어야 한다.
- 환율 오류 같은 숫자 기댓값은 Rust 테스트가 고정한 값을 옮겨 적은 것이다. 직접 실행해서 확인한 것은 아니다.
- 모델 ID(`claude-opus-5-5`, `gpt-6.x` 등)는 코드에 박힌 값 그대로이고, 현재 유효한지는 확인하지 않았다.