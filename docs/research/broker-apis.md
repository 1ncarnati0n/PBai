# 토스증권 · KIS Open API 조사

- 조사일: 2026-12-20
- 범위: 국내 트랙 · 미국 트랙 데이터 공급원(읽기 전용)
- 확인 수준 표기:
  - 원문: 공식 문서 · 공식 저장소를 직접 읽음
  - 검색요약: 검색 결과 요약으로만 확인
  - 미확인: 확인하지 못함
- 기존 Rust 코드 위치는 태그 `legacy-rust` 기준이다.

## 결론
1. 토스증권은 계좌, 보유, 시세, 일봉·1분봉, 환율, 장 캘린더, WebSocket을 모두 한 키와 한 토큰으로 제공한다. 국내와 미국이 같은 스키마다(원문). 읽기 전용 통합 공급원 후보 1순위다.
2. 토스증권의 걸림돌은 세 가지다.
   - 허용 IP 등록이 필수이고, 미등록이면 403이다.
   - 클라이언트당 유효 토큰이 1개뿐이라 재발급하면 이전 토큰이 즉시 죽는다.
   - 봉 단위가 `1m`, `1d` 두 가지뿐이다.
3. KIS는 주봉·월봉·년봉, 국내 과거 분봉(최대 1년 보관), 미국 무료 지연체결가 WebSocket에서 토스증권을 보완한다. 대신 계좌번호 8-2 체계, TR ID, 거래소 코드 체계가 다르고 응답이 FID 필드 형태라 어댑터 비용이 크다.
4. 기존 Rust 코드에서 새 구현이 반드시 가져갈 규칙은 세 가지다.
   - 현금 조회가 실패하면 0으로 대체하지 않고 "빠짐"으로 표시한다.
   - 환율이 대체값이면 `ConfigFallback`으로 표시한다.
   - 환율 값의 범위와 통화쌍을 검증한다.
5. 기존 코드의 위험이 하나 있다. `dto.rs:148-153`의 통화 추정은 6자리 전부 숫자일 때만 KRW로 판정한다. 토스 문서는 국내 코드에 `0101N0`처럼 영문이 섞인 6자리도 있다고 밝혔다(원문). 이런 종목은 USD로 오분류될 수 있다. 새 구현에서는 `marketCountry`와 `currency` 필드를 우선 쓰고 추정은 마지막 수단으로만 쓴다.

## 1. 토스증권

### 1-1. 기존 Rust 구현
`lib.rs` 1~400줄과 `dto.rs` 전체를 읽었다. `lib.rs` 400줄 이후는 읽지 않았다(미확인).

| 엔드포인트 | 용도 | 비고 |
|---|---|---|
| `POST /oauth2/token` | client_credentials 토큰 | form 전송. `expires_in` 기본값 86400, 최소 120초로 보정. 만료 60초 전에 갱신 |
| `GET /api/v1/accounts` | 계좌 목록 | `accountNo`, `accountSeq`, `accountType` |
| `GET /api/v1/holdings` | 보유 종목 | 헤더 `X-Tossinvest-Account`. 응답은 통화별 합계(krw/usd)와 `items` |
| `GET /api/v1/buying-power?currency=` | 통화별 매수가능 | `cashBuyingPower`. KRW와 USD를 각각 호출 |
| `GET /api/v1/exchange-rate` | USD/KRW | `midRate`를 먼저 읽고 없으면 `rate` |
| `GET /api/v1/candles` | 일봉 | `interval=1d`, `count` 1~200 |

**보유 종목 필드**
- 식별: `symbol`, `name`, `marketCountry`, `currency`
- 수량·가격: `quantity`, `averagePurchasePrice`, `lastPrice`
- 평가: `marketValue.{purchaseAmount, amount, amountAfterCost}`
- 손익: `profitLoss.{amount, amountAfterCost, rate, rateAfterCost}`
- 수익률은 소수 비율이다(`0.1077` = 10.77%).
- 숫자는 모두 문자열이어서 `de_decimal`로 받는다.

**알려진 실패 처리**
- 현금 조회 실패, 파싱 실패, `cashBuyingPower` 누락, 응답 통화 불일치는 모두 `None`이다. 0으로 대체하지 않는다(`lib.rs:~245`). 진짜 0은 `Some(0)`이다.
- 환율 실패 또는 추출 실패 시 설정 기본값을 `FxRate::fallback`으로 표시해 쓴다.
- 환율 값은 500~5000 범위 안에 있어야 한다. 통화쌍은 USD/KRW만 허용하고 KRW/USD 역방향은 거부한다.
- 401은 1회에 한해 토큰을 갱신하고 재시도한다. 429는 500ms × 2^n 백오프로 최대 3회 시도한다.
- 403은 "공인 IP 등록 확인" 오류로 변환한다.
- 호출 간격은 전역 220ms 게이트다.
- `get_candles`는 `nextBefore` 페이지네이션을 쓰지 않는다.
- 429의 `Retry-After` 헤더는 쓰지 않는다. 문서는 이 헤더를 따르라고 권장한다.

### 1-2. 공식 문서 확인 (OpenAPI 1.2.32, 개요 md, FAQ md, AsyncAPI)

| 항목 | 내용 | 수준 |
|---|---|---|
| 시세 | 현재가 `/prices`(최대 200종목 일괄), 호가, 최근체결, 상하한가 | 원문 |
| 봉 | `interval`은 `1m`, `1d`만 지원(주·월 없음). 최대 200개, 최신순. `before`와 `nextBefore`로 페이지네이션. `adjusted` 기본값 true | 원문 |
| 과거 한도 | 1분봉은 국내 2022-11-23 이후, 미국 2021-12-01 이후. 일봉은 기간 제한 없음 | 원문(FAQ) |
| 미국 지원 | 시세, 보유, 환율, 캘린더를 모두 지원. 시세는 일부 거래소 기준이며 NBBO가 아니다 | 원문 |
| 실시간 | WebSocket `wss://openapi-ws.tossinvest.com/ws/v1`. 채널은 `trade:{kr/us:종목}`, `orderbook:*`, 개인 주문 이벤트. 호가는 전체 스냅샷. 공식 문서가 "REST만 제공"이라는 AlgoLab 글과 상충하는 것은 서드파티 쪽이 틀린 것으로 판단 | 원문 |
| WS 한도 | 계정당 동시 연결 2개. 연결당 구독 100건. 선언 5회/초. PING 60초 간격 권장, 클라이언트 무수신 180초면 종료 | 원문 |
| 호출 제한 | 클라이언트 × API 그룹별 초당 한도. 응답 헤더 `X-RateLimit-*`와 `Retry-After`를 제공 | 원문 |
| 토큰 | 유효 토큰은 클라이언트당 1개. 재발급하면 이전 토큰은 `token-revoked`(401). refresh token은 없음 | 원문 |
| 토큰 수명 | `expires_in`의 스키마 예시가 86400. 실제 수명 보장은 명시되지 않음 | 미확인 |
| IP 허용 | WTS의 Open API 설정에서 허용 IP를 등록. 미등록이면 REST와 WS 모두 403. 클라우드 대역을 별도로 막지는 않지만 고정 IP가 필요 | 원문 |
| 실시간 무료·지연 여부 | 지연 시간이나 유료 여부 언급이 없음 | 미확인 |

**호출 제한 중 우리에게 해당하는 그룹**

| 그룹 | 한도 | 해당 API |
|---|---|---|
| `AUTH` | 초당 5회 | 토큰 발급 |
| `ACCOUNT` | 초당 1회 | 계좌 |
| `ASSET` | 초당 5회 | 보유 |
| `ORDER_INFO` | 초당 6회, 09:00~09:10 KST는 3회 | buying-power. 주문 그룹이어도 조회 전용으로 쓸 수 있음 |
| `MARKET_DATA` | 초당 15회 | 현재가 |
| `MARKET_DATA_CHART` | 초당 20회 | 봉 |
| `MARKET_INFO` | 초당 3회 | 환율, 캘린더 |

의심 IP 대역은 초당 1회로 제한된다(원문).

**기타**
- 환율은 1분 주기이고, 참고용 표시 환율이다.
- 응답에 `rate`(매수환율)와 `midRate`(매매기준율)가 같이 온다. 기존 코드는 `midRate`를 우선한다.
- 장 캘린더는 `/market-calendar/KR`과 `/US`가 전일·당일·익일 3영업일을 KST로 준다. 미국 휴장일에는 4세션이 모두 null이다(원문).

## 2. KIS (공식 GitHub koreainvestment/open-trading-api, 샘플 코드의 docstring)

| 항목 | 내용 | 수준 |
|---|---|---|
| 도메인 | 실전 `https://openapi.koreainvestment.com:9443`, 모의 `https://openapivts.koreainvestment.com:29443`. WS는 실전 `ws://ops.koreainvestment.com:21000`, 모의 `:31000` | 원문(`kis_devlp.yaml`) |
| 접근토큰 | `POST /oauth2/tokenP`(appkey, appsecret). 응답의 `access_token_token_expired`에 만료일시가 들어 있고 샘플은 이를 파일에 캐시. "1분당 1회 발급" | 원문(README, `kis_auth.py`) |
| 토큰 수명 | 24시간, 6시간 이내 재발급 시 같은 토큰을 반환 | 검색요약 |
| 승인키 | `POST /oauth2/Approval`에 appkey와 secretkey를 보내 `approval_key`를 받고, 이를 WS 헤더로 사용 | 원문 |
| 호출 제한 | 샘플 코드 간격이 실전 0.05초, 모의 0.5초. README는 모의가 낮은 한도라 `EGW00201`(초당 거래건수 초과)이 난다고 안내. 실전 초당 20건은 확인된 공식 수치가 아님 | 샘플 코드는 원문, 20건은 검색요약 |
| WS 구독 한도 | 세션당 41건 | 검색요약 |

### 국내
| 기능 | 엔드포인트와 TR | 한도 | 수준 |
|---|---|---|---|
| 현재가 | `inquire-price`, FHKST01010100 | | 원문 |
| 일·주·월·년봉 | `inquire-daily-itemchartprice`, FHKST03010100 | 호출당 100건. 수정주가 플래그 `0=수정, 1=원주가` | 원문 |
| 당일 분봉 | `inquire-time-itemchartprice`, FHKST03010200 | 호출당 30건. 전일 분봉 없음 | 원문 |
| 과거 일별 분봉 | `inquire-time-dailychartprice`, FHKST03010230 | 실전 호출당 120건. 최대 1년 보관 | 원문 |
| 잔고 | `inquire-balance`, TTTC8434R(모의 VTTC8434R) | 실전 50건 / 모의 20건 단위 연속조회 | 원문 |
| 자산 현황 | `inquire-account-balance`, CTRP6548R | | 원문 |
| 휴장일 | `chk-holiday`, CTCA0903R | 원장 부하 때문에 "가급적 1일 1회" | 원문 |
| 실시간 체결 | H0STCNT0(KRX), H0UNCNT0(통합) | 실전·모의 TR 동일 | 원문 |
| 무료 여부 | 국내 실시간의 유료 여부 언급 없음 | | 미확인 |

시장 구분 코드는 `J`=KRX, `NX`=NXT, `UN`=통합이다.

### 미국(해외)
| 기능 | 엔드포인트와 TR | 비고 | 수준 |
|---|---|---|---|
| 현재체결가 | `overseas-price/.../price`, HHDFS00000300 | EXCD 예: `NAS` | 원문 |
| 기간별 시세 | `.../dailyprice`(일·주·월 구분, 수정주가 `modp`) | 일반 미국 종목은 이쪽을 써야 함. 구분 코드 값은 예시(`0`)만 확인했고 전체 코드표는 미확인 | 원문 |
| 종목·지수 차트 | `.../inquire-daily-chartprice` | 일·주·월·년 지원. 미국 주식은 다우30, 나스닥100, S&P500 종목만 가능 | 원문 |
| 분봉 | `.../inquire-time-itemchartprice`, HHDFS76950200 | `nrec` 최대 120. 주간거래는 1일치만. 전체 조회 가능 기간은 | 한도 120은 원문, 전체 기간은 미확인 |
| 잔고 | `inquire-balance`(TTTS3012R, 모의 VTTS3012R) | 거래소 코드 `NASD`, `NYSE`, `AMEX` | 원문 |
| 체결기준 현재잔고 | `inquire-present-balance`, CTRP6504R | 응답에 `bass_exrt`(기준환율)와 `frst_bltn_exrt`(최초고시환율) 포함 | 원문 |
| 결제일 | `countries-holiday`, CTOS5011R | "해외결제일자조회"라서 시장 휴장일 API가 아님 | 원문 |
| 실시간 | HDFSCNT0 "실시간지연체결가". 기본은 무료 지연체결가 | docstring에 "미국 - 실시간무료(0분지연) / 홍콩·베트남·중국·일본 - 15분지연". 유료 시세는 HTS에서 신청. 당일 시가는 익일 정정될 수 있음 | 원문 |

모의 환경의 해외 분봉과 시세 지원 범위, 해외 휴장일 API의 실제 존재 여부는 미확인이다.

## 3. 역할 분담 제안
아래는 판단이고, 근거 열의 사실은 위 표에서 가져왔다.

| 기능 | 1순위 | 2순위 | 근거 |
|---|---|---|---|
| 계좌, 보유, 매수가능(양 트랙) | 토스증권 | KIS | 토스는 보유와 통화별 합계를 한 호출로 주고 이미 구현 경험이 있다. KIS는 국내와 해외 잔고가 별도 호출이고 계좌번호 8-2 체계다 |
| 일봉 이력 | 토스증권 | KIS | 두 트랙이 같은 스키마이고, 일봉 기간 제한이 없으며, 호출 한도(초당 20)가 넉넉하다. 단, 수정주가 처리가 다르다(4절) |
| 주봉·월봉 | KIS | 일봉에서 직접 계산 | 토스에는 주·월 봉 단위가 없다 |
| 분봉 이력 | 토스증권 | KIS | 토스는 국내 2022-11-23, 미국 2021-12-01부터 제공한다. KIS 국내는 최대 1년이고 호출당 120건이다 |
| 실시간 | 토스증권 WebSocket | KIS WebSocket | 같은 토큰으로 국내와 미국을 모두 받는다. KIS 미국은 0분 지연 무료라고 docstring에 있으므로 폴백 후보다 |
| 환율 | 토스증권 | KIS 잔고 응답의 `bass_exrt` | 토스는 1분 주기 환율 API가 있다 |
| 장 캘린더 | 토스증권 `market-calendar` | KIS `chk-holiday` | 토스는 KR과 US 모두 제공하고 KIS 국내는 1일 1회 권장이며, 해외는 결제일 조회뿐이다 |

**설계에 영향을 주는 운영 제약**
- 토스 토큰은 서버 프로세스 하나가 독점해서 공유해야 한다. 프로세스마다 발급하면 서로를 무효화한다.
- 토스 WebSocket은 토큰이 만료되면 연결이 끊긴다(`auth-revoked`). 만료 전에 재발급하고 재연결하는 로직이 필요하다.
- 토스 허용 IP는 고정 IP여야 한다. 노트북이나 클라우드 인스턴스로 옮기면 403이 난다. 배포 위치가 이 조건에 맞는지 확인이 필요하다.
- KIS 토큰은 1분에 1회만 발급된다. 만료일시를 캐시하고 재시작 때 다시 쓰는 방식이 필요하다.
- KIS 계좌 자격 증명은 이 조사에서 사용자 계좌 보유 여부를 확인하지 않았다. 계좌가 없으면 KIS는 시세 전용 보조가 된다.

## 4. 공통 데이터 모델에 영향을 주는 사실

| 항목 | 토스증권 | KIS | 수준 |
|---|---|---|---|
| 국내 코드 | 6자리, 숫자 또는 영문·숫자 혼합(예: `0101N0`) | 6자리 종목코드 | 토스 원문, KIS 원문 |
| 미국 코드 | 영문 티커만. `.`과 `-` 허용(예: `BRK.B`). 거래소 코드 없음 | 티커 + 거래소 코드가 필요 | 원문 |
| 거래소 코드 | 해당 없음 | 시세는 `NAS`, `NYS`, `AMS`. 잔고는 `NASD`, `NYSE`, `AMEX`. 현재잔고는 `01`~`05`. 실시간 키는 `DNASAAPL`처럼 접두 `D` + 거래소 + 티커. API마다 코드 체계가 다르다 | 원문(docstring과 예제) |
| 가격 | 문자열 decimal. 국내는 원 정수, 미국은 USD 소수 | 문자열. 필드가 FID 이름 | 원문 |
| 시간대 | 모든 시각을 KST(+09:00)로 표기. 1분봉 timestamp는 봉 종료 시각. 일봉 timestamp는 현지 자정을 KST로 쓴 값(미국 2026-10-05은 `13:00+09:00`, 서머타임 아닐 때 `14:00+09:00`). 미국 거래일은 뉴욕 전일 20:00~당일 20:00 | 샘플은 `YYYYMMDD` 문자열 | 토스 원문, KIS 미확인 |
| 수정주가 | `adjusted` 기본 true. 국내는 기준가가 직전 종가와 다르면 적용. 미국은 5% 초과 차이일 때만 적용되어 소액 배당은 반영되지 않음. 분할·배당 종류는 구분하지 않음 | 국내 `0=수정, 1=원주가`(값 의미가 직관과 반대), 미국 `modp` | 원문 |
| 휴장일 | `market-calendar` KR/US | 국내 `chk-holiday`(1일 1회 권장), 해외는 결제일 조회뿐 | 원문 |

**모델에 반영할 점**
- 종목 키는 `(market, symbol)`로 두고, 거래소 코드는 KIS 어댑터 안에서만 변환한다.
- 일봉의 날짜는 KST로 저장하지 말고 "현지 거래일"로 정규화한다. 그렇지 않으면 미국 일봉이 서머타임에 따라 하루씩 어긋난다.
- 공급원에 따라 수정주가 방식이 달라서, 봉마다 `adjusted` 여부와 `source`를 기록하는 편이 안전하다.
- 환율은 `rate`와 `midRate` 중 무엇을 쓸지 정해야 한다(미결정).

## 하지 않은 것과 위험
- KIS 공식 포털 본문은 가져오지 못했다(WebFetch가 내비게이션만 반환). KIS의 호출 한도, 토큰 수명, WS 41건 제한은 대부분 검색요약이다.
- KIS 샘플 코드는 `examples_llm`의 docstring 위주로 읽었다. 응답 필드 단위 비교는 하지 않았다.
- 토스의 실시간 지연 여부, 실제 토큰 수명, KIS 해외 분봉의 전체 조회 가능 기간은 미확인이다. 설계 전에 실제 호출로 확인하길 권한다.
- 토스 허용 IP 제약이 배포 위치를 좌우한다. 이 점은 아키텍처 결정에서 가장 먼저 짚어야 한다.

**주요 출처**
- 토스증권: [llms.txt](https://developers.tossinvest.com/llms.txt), [개요](https://openapi.tossinvest.com/openapi-docs/overview.md), [FAQ](https://openapi.tossinvest.com/openapi-docs/faq.md), [OpenAPI JSON](https://openapi.tossinvest.com/openapi-docs/latest/openapi.json), [AsyncAPI JSON](https://openapi.tossinvest.com/openapi-docs/latest/asyncapi.json)
- KIS: [GitHub 저장소](https://github.com/koreainvestment/open-trading-api), [README](https://raw.githubusercontent.com/koreainvestment/open-trading-api/main/README.md), [`kis_devlp.yaml`](https://raw.githubusercontent.com/koreainvestment/open-trading-api/main/kis_devlp.yaml), [`kis_auth.py`](https://raw.githubusercontent.com/koreainvestment/open-trading-api/main/examples_user/kis_auth.py), [API 포털 llms.txt](https://apiportal.koreainvestment.com/llms.txt), [AlgoLab 토큰 글](https://algolab.co.kr/blog/kis-api-access-token-expiry-refresh-2026)(검색요약)

**읽은 로컬 파일**
- `crates/pbai-toss/src/lib.rs`
- `crates/pbai-toss/src/dto.rs`
