# 조사 기록 (2026-12-19 ~ 21)

PBai 화면 · 구조를 정하려고 모은 조사 보고서입니다. 각 보고서는 항목마다 출처와 확인 여부(원문 확인 / 검색 요약 / 미확인)를 적었습니다. 결정 근거로 쓸 때는 그 표시를 함께 봅니다.

2026-12-21에 책 10권을 끝까지 다시 읽은 2차 보강을 붙였습니다. 책을 다룬 보고서는 맨 앞의 "0-1. 2차 보강으로 바뀐 것"에 바뀐 판정을, 끝의 "보강 —" 절에 장별 결과를 적었습니다. 1차 판정과 다르면 0-1 절을 따릅니다.

보고서에 나오는 `변환텍스트/`, `색인/`, `EPUB압축해제/`, `세션임시/` 경로는 조사 때 쓴 저장소 밖 임시 폴더입니다. 책 텍스트 · 색인은 `tools/make-texts.sh`로 같은 줄 번호로 다시 만들 수 있지만, 조사 에이전트가 쓴 시뮬레이션 · 재현 스크립트(`sim.py`, `chk7.py` 등)는 보관하지 않았습니다. 그 결과는 "조사자 계산"으로 표시돼 있습니다.

| 파일 | 내용 | 정한 것 |
|---|---|---|
| [ui-references.md](ui-references.md) | 투자 · 리서치 · 에이전트 제품의 UI 사례 | 근거 노트 중심 + 링크 위젯 + 에이전트 레일 조합안 |
| [ux-evidence.md](ux-evidence.md) | 설명 · 인용 · 불확실성 표현 · 알림에 관한 연구와 근거 세기 | 문장 라벨(관측 · 계산 · 해석 · 확인 불가), 먼저 내 판단 적기 |
| [knowns-components.md](knowns-components.md) | Knowns UI 무료 컴포넌트 사양, Pro 항목 공개 설명, 라이선스, 다크 토큰 | 무료(MIT) 20개 구조 참고, Pro는 공개 설명만 보고 자체 구현 |
| [bundle-update.md](https://github.com/1ncarnati0n/PBai_backEnd/blob/legacy-rust/docs/research/bundle-update.md) (태그 `legacy-rust`에만 있음, 더는 쓰지 않음) | macOS .app/.dmg 번들과 자동 업데이트 후보, 서명 없는 맥 동작 | 추천: cargo-packager + `gpui-updater-pre`(검증 정책 `Signature` 이상), 맥에서 시험 후 채택 |
| [broker-apis.md](broker-apis.md) | 토스증권 · KIS Open API 비교 (2026-12-20) | 토스 1순위, KIS 보완. 백엔드 한 대가 토스 토큰을 독점 |
| [stack-versions.md](stack-versions.md) | Go · Svelte 스택 버전과 라이선스 (2026-12-20) | 버전 고정 목록, 미확인 항목은 뼈대에서 확인 |
| [architecture-spine.md](architecture-spine.md) | 뼈대 대안: 판단 일지, 출처 추적, 포트폴리오 시스템, AI 근거 모델, 알림 상태 (2026-12-20) | 권장: 실행(Run) 중심 출처 뼈대. 결정 대기 |
| [quant-evidence.md](quant-evidence.md) | 퀀트 교과서와 과학적 근거, PBai 규칙 후보 (2026-12-20) | 근거 강함은 "평균-분산으로 비중 정하지 않기", "백테스트 시도 횟수 기록" 둘. 결정 대기 |
| [paleologo-notes.md](paleologo-notes.md) | Paleologo 두 권 원문 정독 (2026-12-20, 전권 보강 2026-12-21) | 노출과 환위험 기여를 함께 보이기. 집중 한도 CPR²/N의 N은 후보 유니버스 크기이고 손익분기 상한이다. `half_life`는 K^h=½로 명시하고 상관용을 따로 둔다. RAS 식 √(2lnN/T) 확인. 거래 비용 수치는 책에 없다. 결정 대기 |
| [price-adjustment.md](price-adjustment.md) | 수정주가 · 기업 행위 처리, 토스 · KIS가 주는 것 (2026-12-20) | 당시 값 먼저 보이기, 조정가와 원가격 묶음을 함께 고정. 결정 대기 |
| [ai-critique.md](ai-critique.md) | ACH · LLM 비판의 근거, 경쟁 설명을 낼 시점 (2026-12-20) | 기간 · 누락 검사는 코드로, 경쟁 설명은 요청할 때만. 결정 대기 |
| [judgment-record.md](judgment-record.md) | 판단 노트의 확신도 · 대안 · 재검토 기록 (2026-12-20) | 확신도는 선택, 대안은 "변경"일 때만 필수, 재검토 기록은 별도. 결정 대기 |
| [practitioner-books-notes.md](practitioner-books-notes.md) | Hilpisch 3권 · Karasan 실무서 (2026-12-20, 전권 보강 2026-12-21) | 시연서라 결과 숫자는 근거로 안 씀. 여러 결과가 다수 클래스 · 매수보유 · 항상 숏 같은 단순 기준선을 못 넘는다(책 안 결함 목록은 학습 문항 소재). VaR 사후검증 · EWMA는 이 책들이 근거가 아니다. 일봉 유동성 지표는 MLRisk ch.7에 있다. RL은 범위 밖. 결정 대기 |
| [afml-notes.md](afml-notes.md) | López de Prado AFML: 백테스트 엔진이 강제 · 저장할 것, DSR · PBO와 RAS, HRP 대 1/N, 메타 라벨링 (2026-12-20, 2차 보강 2026-12-21) | 기본은 워크포워드 + 시도 기록, CPCV는 모수 적합 변형에만. RAS + Lo 구간 기본, PSR/DSR 펼침, PBO 선택. HRP 가중치 기각 · 군집 표시 채택. 2차: 공시일 기준 재무, 일봉 미시구조 지표(Corwin–Schultz · Amihud 등) 선택 채택, ETF 트릭 변형. 결정 대기 |
| [factor-ml-notes.md](factor-ml-notes.md) | Bali–Engle–Murray EAP · Coqueret–Guida MLFI, Grinold–Kahn 기본 법칙(2차 자료) (2026-12-20, 두 책 2차 보강 2026-12-21) | 보유 10~30종목으로 정렬 · FM · ML 팩터 모형은 `withheld`. 넓은 시장 추정 + 보유 종목은 노출만. 팩터는 롱온리 수익원이 아니라 위험 · 특성 표시. 일봉 계산 규칙(베타 12개월 · 최소 200일 등) 채택. MLFI 식 12.1~12.3은 롱온리가 아니다. 결정 대기 |
| [allocation-theory-notes.md](allocation-theory-notes.md) | Nagel *Machine Learning in Asset Pricing* · Palomar *Portfolio Optimization* 온라인판: 견고한 배분, 공분산 기간, 무작위 다중 백테스트 (2026-12-20, Nagel 보강 2026-12-21) | 평균 쓰는 MV 기각, 위험 기반 배분은 참고 배분으로. HRP 보류. 공분산 T≈10N + 축소(Ledoit–Wolf 강도 1/T²). 반감기 63일(K^h=½)이면 N≥19에서 `estimated`. 결정 대기 |
| [tutor-learning.md](tutor-learning.md) | AI 튜터 · 학습과학 근거, 튜터 역할 허용 · 금지, 학습 기록, 커리큘럼 초안, 강의 채택 확인 (2026-12-20, 원문 대조 보강 2026-12-21) | 먼저 예측 · 단계적 풀이 예제, 튜터 숫자는 Go 계산값에서만, 학습 기록은 원시 시도 단위. 간격 반복 · 풀이 예제 근거에 단서 추가, 자본시장법 제7조 제3항은 2024-08-14부터 "개별성 없는 조언" 문구. 결정 대기 |
| [quant-trends-2026.md](quant-trends-2026.md) | 2025-01 이후 퀀트 경향: 방법론(백테스트 · 비용 · 큰 모형 반박) · AI 에이전트 · 한국 시장 · 규제 (2026-12-21) | 기존 판정을 뒤집은 자료 없음. 시점 일치 자료를 DSR과 별개 관문으로, 비용은 엔진 기본값, 에이전트 숫자에 기간 · 단위 · 기준 일치 검사. LLM 수익 예측은 `withheld`. 토스에 전 종목 · 상장폐지 항목 있음. 결정 대기 |
| [trading-costs-kr.md](trading-costs-kr.md) | 한국 투자자의 거래 비용 · 세금: 국내 트랙(수수료 · 증권거래세 · ETF 과세 · 호가 단위)과 미국 트랙(수수료 · SEC Fee · 환전 · 양도세 · 배당) (2026-12-21) | 비용은 날짜 붙은 설정 표로. 국내는 매도 거래세 0.20%(2026 환원)가 대부분, 미국은 수수료(토스 약 10bp · KIS 25bp)가 대부분, 환전은 입출금 흐름에만. 해외 양도세는 연 단위 정산 · 세후는 `estimated`. 결정 대기 |
| [wealth-methods-2026.md](wealth-methods-2026.md) | 개인 자산운용 전체의 방법론: 자산배분 · 위험 한도 관리 · 규칙 기반 적극적 전략 · 비상금과 은퇴와 절세 계좌 · 전략 갱신 기준 (2026-12-24) | 판정표와 추천 기본 전략은 맨 앞. 해외 주식 비헤지를 기본값 후보로(원화 근거 약 → 보통), 위험 상한은 바닥 자금과 급락 손실액으로 계산, 추세 · 변동성 규칙은 방어용 보류, 전략 교체의 기본값은 유지. 결정 대기 |

Knowns UI 무료 컴포넌트는 MIT License, Copyright (c) 2026 Knowns Lab입니다. Pro 항목은 소스를 보지 않았고 공개 페이지 설명만 인용했습니다.
