# 조사 기록 (2026-12-19 ~ 20)

PBai 화면 · 구조를 정하려고 모은 조사 보고서입니다. 각 보고서는 항목마다 출처와 확인 여부(원문 확인 / 검색 요약 / 미확인)를 적었습니다. 결정 근거로 쓸 때는 그 표시를 함께 봅니다.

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
| [paleologo-notes.md](paleologo-notes.md) | Paleologo 두 권 원문 정독 (2026-12-20) | 노출과 환위험 기여를 함께 보이기. 단일 종목 상한 CPR²/N은 개별주 묶음에만 해당하며 CPR을 재기 전에는 균등 비중과 같다. 결정 대기 |
| [price-adjustment.md](price-adjustment.md) | 수정주가 · 기업 행위 처리, 토스 · KIS가 주는 것 (2026-12-20) | 당시 값 먼저 보이기, 조정가와 원가격 묶음을 함께 고정. 결정 대기 |
| [ai-critique.md](ai-critique.md) | ACH · LLM 비판의 근거, 경쟁 설명을 낼 시점 (2026-12-20) | 기간 · 누락 검사는 코드로, 경쟁 설명은 요청할 때만. 결정 대기 |
| [judgment-record.md](judgment-record.md) | 판단 노트의 확신도 · 대안 · 재검토 기록 (2026-12-20) | 확신도는 선택, 대안은 "변경"일 때만 필수, 재검토 기록은 별도. 결정 대기 |
| [practitioner-books-notes.md](practitioner-books-notes.md) | Hilpisch 3권 · Karasan 실무서 선별 (2026-12-20) | 시연서라 결과 숫자는 근거로 안 씀. EWMA 변동성, VaR 사후검증, t+1 체결, 단순 기준 비교를 가져옴. RL 책은 범위 밖. 결정 대기 |
| [afml-notes.md](afml-notes.md) | López de Prado AFML(읽은 범위는 §2): 백테스트 엔진이 강제 · 저장할 것, DSR · PBO와 RAS, HRP 대 1/N, 메타 라벨링 (2026-12-20) | 기본은 워크포워드 + 시도 기록, CPCV는 모수 적합 변형에만. RAS + Lo 구간 기본, PSR/DSR 펼침, PBO 선택. HRP 가중치 기각 · 군집 표시 채택. 메타 라벨링 범위 밖. 결정 대기 |
| [factor-ml-notes.md](factor-ml-notes.md) | Bali–Engle–Murray EAP · Coqueret–Guida MLFI(읽은 범위는 각 Part §2), Grinold–Kahn 기본 법칙(2차 자료) (2026-12-20) | 보유 10~30종목으로 정렬 · FM · ML 팩터 모형은 `withheld`. 넓은 시장 추정 + 보유 종목은 노출만. 종목 선정 연구 플랫폼 확장은 지금은 권하지 않음. 결정 대기 |
| [allocation-theory-notes.md](allocation-theory-notes.md) | Nagel *Machine Learning in Asset Pricing* · Palomar *Portfolio Optimization* 온라인판: 견고한 배분, 공분산 기간, 무작위 다중 백테스트 (2026-12-20) | 평균 쓰는 MV 기각, 위험 기반 배분은 참고 배분으로. HRP 보류. 공분산 T≈10N + 축소. 결정 대기 |
| [tutor-learning.md](tutor-learning.md) | AI 튜터 · 학습과학 근거, 튜터 역할 허용 · 금지, 학습 기록, 커리큘럼 초안, 강의 채택 확인 (2026-12-20) | 먼저 예측 · 단계적 풀이 예제, 튜터 숫자는 Go 계산값에서만, 학습 기록은 원시 시도 단위. 결정 대기 |

Knowns UI 무료 컴포넌트는 MIT License, Copyright (c) 2026 Knowns Lab입니다. Pro 항목은 소스를 보지 않았고 공개 페이지 설명만 인용했습니다.
