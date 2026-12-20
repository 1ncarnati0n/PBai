# 조사 기록 (2026-12-19)

PBai 화면 · 구조를 정하려고 모은 조사 보고서입니다. 각 보고서는 항목마다 출처와 확인 여부(원문 확인 / 검색 요약 / 미확인)를 적었습니다. 결정 근거로 쓸 때는 그 표시를 함께 봅니다.

| 파일 | 내용 | 정한 것 |
|---|---|---|
| [ui-references.md](ui-references.md) | 투자 · 리서치 · 에이전트 제품의 UI 사례 | 근거 노트 중심 + 링크 위젯 + 에이전트 레일 조합안 |
| [ux-evidence.md](ux-evidence.md) | 설명 · 인용 · 불확실성 표현 · 알림에 관한 연구와 근거 세기 | 문장 라벨(관측 · 계산 · 해석 · 확인 불가), 먼저 내 판단 적기 |
| [knowns-components.md](knowns-components.md) | Knowns UI 무료 컴포넌트 사양, Pro 항목 공개 설명, 라이선스, 다크 토큰 | 무료(MIT) 20개 구조 참고, Pro는 공개 설명만 보고 자체 구현 |
| [bundle-update.md](https://github.com/1ncarnati0n/PBai_backEnd/blob/legacy-rust/docs/research/bundle-update.md) (태그 `legacy-rust`에만 있음, 더는 쓰지 않음) | macOS .app/.dmg 번들과 자동 업데이트 후보, 서명 없는 맥 동작 | 추천: cargo-packager + `gpui-updater-pre`(검증 정책 `Signature` 이상), 맥에서 시험 후 채택 |
| [broker-apis.md](broker-apis.md) | 토스증권 · KIS Open API 비교 (2026-12-20) | 토스 1순위, KIS 보완. 백엔드 한 대가 토스 토큰을 독점 |
| [stack-versions.md](stack-versions.md) | Go · Svelte 스택 버전과 라이선스 (2026-12-20) | 버전 고정 목록, 미확인 항목은 뼈대에서 확인 |

Knowns UI 무료 컴포넌트는 MIT License, Copyright (c) 2026 Knowns Lab입니다. Pro 항목은 소스를 보지 않았고 공개 페이지 설명만 인용했습니다.
