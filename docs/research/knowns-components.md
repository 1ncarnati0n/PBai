# Knowns UI 조사: PBai용 컴포넌트 · 템플릿 · 테마 (2026-12-19 조사)

## 다시 말하기
- 목표: PBai(조회 전용 투자 컨설팅 앱)의 "근거 노트 + 링크 위젯 + 에이전트 레일" UX에 쓸 Knowns UI 무료 구조를 라이선스 문제 없이 확정한다.
- 성공 기준: 라이선스 원문 인용, 항목별 무료/Pro 확정, 무료 소스의 사양 요약, Pro는 공개 설명만, 다크 토큰 값, PBai 매핑 표.
- 내 가정 하나: PBai는 React 19 + Tailwind v4 + shadcn 구조가 아니어도 되며, 무료 소스는 "구조와 사양을 참고해 PBai 스택으로 다시 쓰거나(MIT라 복사도 가능) 그대로 설치"하는 두 길이 열려 있다. PBai 쪽 스택은 이번에 확인하지 않았다(미확인).

## 0. 결론 요약
1. 무료 코드는 MIT, "Copyright (c) 2026 Knowns Lab". 복사 · 수정 · 판매 제품 포함 가능, 조건은 저작권/라이선스 고지 유지.
2. Pro와 비슷한 기능을 직접 만드는 것 자체를 막는 문구는 License/Terms 원문에 없다(원문 전체를 직접 받아 읽고 compete/similar/recreate/reverse를 검색해 확인). 금지는 Pro 재판매/공개, Pro 소스 공개 저장소 게시, "Knowns UI와 경쟁하는 제품을 Pro 항목으로 만들기", 키 공유뿐. 애매하면 support@knowns.dev에 문의하라고 안내함.
3. 주의: 모델/도구 로고는 MIT도 Pro 라이선스도 아니며 "상업적 목적 사용 금지, 보증 암시 금지". PBai는 로고를 쓰지 않는다(자체 글리프).
4. 무료 후보 19개(컴포넌트 17 + 템플릿 2) 전부 무료 확인. Pro 후보로 분류했던 Thinking State도 무료로 뒤집힘 -> 무료 확정 20개. Pro 확정 9개(컴포넌트 7 + 템플릿 2).
5. 무료 저장소에는 CSS 색 테마 파일이 없다. 색은 shadcn 표준 변수 + `--kn-accent` 훅이고 값은 /docs/color 에 있다(다크 배경 `oklch(0.145 0 0)` = #0a0a0a).
6. 무료 20개 항목 소스 파일 머리 주석은 전부 `/** @registry name=... */` 메타 주석뿐이고 Copyright 문구는 없다(각 파일 grep으로 확인). 저작권 표기는 저장소 LICENSE에만 있다. 무료 목록 밖의 `empty.tsx`에는 shadcn 저작권 줄("Copyright (c) 2023 shadcn")이 있다 = 파일 단위 고지가 있는 경우도 있으니 다른 항목을 가져올 때는 머리 주석을 확인.

## 1. 라이선스 (확인함, 원문 직접 수신)
출처: https://knowns-ui.com/license (Last updated 7 November 2026), https://knowns-ui.com/terms (Last updated 7 November 2026), https://github.com/knowns-dev/knowns-ui (LICENSE, README). HTML을 직접 받아 텍스트로 바꿔 읽었다. 법률 자문은 아니다.

| 항목 | 원문 | 확인 |
|---|---|---|
| 무료 라이선스 | "Free components, blocks and views are licensed under the MIT License, Copyright (c) 2026 Knowns Lab. In plain words: use them in any project, personal or commercial, change them as you like, and ship them. Keep the copyright and license notice when you share the source." | 확인 |
| LICENSE 파일 | `MIT License` / `Copyright (c) 2026 Knowns Lab` (저장소 clone 후 확인) | 확인 |
| 요약문 | "Free and Pro both go in unlimited personal and client projects. What you can't do is resell the components themselves, as a kit, a library or a registry." | 확인 |
| 허용(Pro 항목 기준 문구) | "Use Pro items in unlimited personal, commercial and client projects." / "Change them however you like." / "Ship them inside your end products, such as websites, web apps, SaaS products, internal tools and desktop or mobile apps, including products you sell or build for clients." | 확인 |
| 금지 1 | "Resell, sublicense or give away Pro items, as they are or changed, as a UI kit, component library, template, theme, design system or registry, or as part of one." | 확인 |
| 금지 2 | "Publish Pro source code where others can copy it, such as a public repository or a public package. Private repositories are fine." | 확인 |
| 금지 3 (경쟁) | "Use Pro items to build a product that competes with Knowns UI, such as another component library or a code generator that hands out our components." | 확인 |
| 금지 4 | "Share your license key outside the developers it covers." | 확인 |
| 의심될 때 | "Write to support@knowns.dev with what you have in mind. If it's within the spirit of this license, we'll usually say yes in writing." | 확인 |
| 로고(중요) | "The third-party names and logos shipped in the icons folder are trademarks of their owners. They are not licensed under MIT or the Pro license ... Don't use the model and tool logos for commercial purposes or in a way that suggests their owners endorse you or your product, and follow their owners' brand rules." 로그인 제공자 마크는 제공자 가이드라인을 지키면 식별 목적으로 사용 가능. | 확인 |
| 데모 아바타 | notionists 스타일 CC0 1.0, 빌드 시 MIT 라이브러리로 생성, 컴포넌트에는 포함되지 않음 | 확인 |
| 종료 | "If an order is refunded, or if you break this license and don't fix it after we tell you, the license for that purchase ends" | 확인 |
| Terms | 코드 권리는 License에 있음("What you may do with the code itself is in the License."). Fair use: 라이선스 검사 · 쿼터 우회 금지, "scrape or bulk-download the Pro registry" 금지. MCP는 무료, Pro 항목은 키가 없으면 요약만. "We won't take away Pro items you have already installed". 준거법 베트남, 분쟁은 호치민시 법원. | 확인 |

해석: 경쟁 금지는 "Pro 항목을 써서" 경쟁 제품(다른 컴포넌트 라이브러리, 컴포넌트를 나눠 주는 코드 생성기)을 만드는 것에 걸려 있다. License/Terms 어디에도 "비슷한 기능을 직접 구현 금지" 문구는 없다(검색 결과: compet/similar 계열 단어는 위 금지 3 한 곳뿐). PBai는 투자 앱이며 UI 킷이 아니다. 이번 조사에서 Pro 소스 · 코드 탭 · 설치는 열지 않았다. PBai를 공개 저장소로 올릴 때는 MIT 고지 파일에 Knowns Lab 저작권 줄을 넣는다.

## 2. 무료 여부 확정 (각 페이지 `https://knowns-ui.com/docs/<slug>` 에서 "This page is Free. Pro adds the agent views, full app suites and templates built on these same parts." 문구 확인)

| 항목 | slug | 결과 | 소스 위치(`registry/knowns/ui/knowns/` 아래) | 줄 수 |
|---|---|---|---|---|
| AI Answer | ai-answer | 무료 | ai-answer/ai-answer.tsx | 613 |
| Citation Fly | citation-fly | 무료 | citation-fly/citation-fly.tsx | 237 |
| Tool Call Card | tool-call-card | 무료 | tool-call-card/tool-call-card.tsx | 457 |
| Trace Waterfall | trace-waterfall | 무료 | trace-waterfall/trace-waterfall.tsx | 786 |
| Agent Plan | agent-plan | 무료 | agent-plan/agent-plan.tsx | 754 |
| Agent Monitor | agent-monitor | 무료 | agent-monitor/agent-monitor.tsx | 675 |
| Agent Fleet | agent-fleet | 무료 | agent-fleet/agent-fleet.tsx | 1605 |
| Live Activity | live-activity | 무료 | live-activity/live-activity.tsx | 305 |
| Conversation List | conversation-list | 무료 | blocks/chat/conversation-list.tsx | 283 |
| Clarify Choice | clarify-choice | 무료 | clarify-choice/clarify-choice.tsx | 197 |
| Message Actions | message-actions | 무료 | message-actions/message-actions.tsx | 350 |
| Chat Composer | chat-composer | 무료 | chat-composer/chat-composer.tsx | 976 |
| Record Header | record-header | 무료 | blocks/crm/record-header.tsx | 168 |
| Record Timeline | record-timeline | 무료 | blocks/crm/record-timeline.tsx | 260 |
| Activity Feed | activity-feed | 무료 | blocks/application/activity-feed.tsx | 541 |
| Area Trend Card | area-trend-card | 무료 | blocks/analytics/area-trend-card.tsx | 223 |
| Context Window | context-window | 무료 | context-window/context-window.tsx | 510 |
| **Thinking State** (Pro 후보였음) | thinking-state | **무료로 뒤집힘** (소스도 공개 repo에 있음; 단 "matrix" 변형만 Pro라고 설명에 적혀 있음) | thinking-state/thinking-state.tsx | 529 |
| 템플릿 App Dashboard | template-app-dashboard | 무료 | blocks/templates/app-dashboard.tsx | 446 |
| 템플릿 Docs Site | template-docs-site | 무료 | blocks/templates/docs-site.tsx | 523 |

공개 repo(README): 무료 228 컴포넌트/블록(레지스트리 항목 285). 저장소에 없는 이름 = Pro: citations, grounded-answer, agent-inbox, run-trace, agent-memory, cost-meter, knowledge-sources + 템플릿 template-agent-team-brief, template-finance-overview (컴포넌트 7 + 템플릿 2 = 9개; 각 docs 페이지에 "Pro ... is part of Knowns UI Pro" 표시 확인).
공통 의존: 거의 모두 `knowns-core`(run store · 타입 · tone · status), `motion`, `button`, `tooltip` 등 공유 파일을 쓴다. 개별 이식하면 이 공유 파일들이 함께 필요하다(공유 파일 열의 근거). 요구 스택: React 19, Tailwind v4, shadcn components.json(README).
URL 주의: 컴포넌트 문서는 `/docs/<slug>` (`/docs/components/<slug>` 는 404). 템플릿 미리보기는 `/templates/template-*`.

## 3. 무료 컴포넌트 사양 (소스 `github.com/knowns-dev/knowns-ui` 직접 clone으로 확인; 문서 `/docs/<slug>` 병행)
읽는 법: 구성 순서 · 상태 · 상호작용 · 접근성은 docs 페이지 설명("What it handles", "States and timing", props)과 소스의 role/aria 속성 목록에서 왔다. 크기 · 간격 · 글자 수치는 소스 파일의 Tailwind 클래스 사용 빈도 집계이며, "어느 클래스가 어느 부분"인지는 일부(아래 '구조 확인' 표시)만 코드 문맥으로 확인했고 나머지는 이름과 빈도로 짝지은 추정이다. 정확한 값이 필요하면 그 부분의 소스 줄을 다시 열어야 한다.

공통 규칙(전 컴포넌트에서 반복): 카드 껍데기 `rounded-2xl border border-border bg-card` (+ 안쪽 1px 하이라이트 그림자 `shadow-[0_1px_2px_rgb(0_0_0/0.04),inset_0_1px_0_color-mix(in_srgb,white_4%,transparent)]`), 본문 13px, 보조 12 / 12.5 / 11.5px, 숫자는 `tabular-nums`, 포커스는 공통 `focusRing`, 호버 배경 `hover:bg-muted/40~60`, 접힘 전환 180ms ease-out, 호버 120ms, 유기적 이동 280ms ease-in-out, `prefers-reduced-motion`이면 전부 즉시(0ms). 모션 토큰은 CSS 변수 `--kn-dur-fast 120ms / --kn-dur 180ms / --kn-dur-slow 280ms / --kn-dur-travel 420ms`, `--kn-ease-out cubic-bezier(0.22,1,0.36,1)`, `--kn-ease-inout cubic-bezier(0.65,0,0.35,1)`.
파일 맨 위 주석(무료 20개 항목의 모든 소스 파일을 grep해 Copyright/©/license 문구 없음 확인): `"use client"; /** @registry name="..." type="ui" title="..." description="..." */`.

### 3.1 AI Answer (ai-answer) https://knowns-ui.com/docs/ai-answer — 확인
- 구성 순서: 질문 제목(선택) → 단계 목록(한 줄로 접힘, 펼침) → 출처 pill(3개 + "+N more") → 본문(문단, `- ` 목록, **굵게**, `코드`, 인용 `[1]`/`[1, 3]`) → 액션 행(Copy, Regenerate, 좋아요/싫어요) → 싫어요면 "What was wrong?" 이유 칩 → 후속 질문 → meta(예 "Answered in 3.4s").
- 크기: 카드 `rounded-2xl border bg-card p-5`, 글자 14px(본문)/12.5px(출처 · 보조)/11.5-12px, 제목 16px, 출처 pill `rounded-full`, 인용 칩 `rounded-[5px] px-1 tabular-nums`, 미리보기 카드 `w-[min(16rem,100dvw-1rem)] rounded-xl border bg-popover/95 p-3 text-[12.5px] backdrop-blur-md`, 아이콘 `size-3`~`3.5`. 간격 `gap-1.5`/`gap-2`/`gap-2.5`.
- 상태: status = thinking(스켈레톤 + "Reading N sources") / streaming(캐럿) / done / stopped / error. 호버 `bg-muted/40`.
- 상호작용: 단어별 페이드 42단어/초(`kn-word` 280ms), 미완성 인용 숨김과 열린 굵게/코드 닫기, 인용 호버/포커스 시 미리보기 카드(120ms), Escape로 닫기, 단계 접힘 화살표 1/4회전, Stop 버튼, `card={false}`면 스레드에 녹임. `onSourceClick(source, n)`.
- 접근성: 본문 `aria-busy`, `aria-live="polite"`, 단계/출처 `aria-expanded`, 좋아요/싫어요 `aria-pressed` + aria-label "Good answer"/"Bad answer", 미리보기 `role="tooltip"` + `aria-describedby`, 인용 `aria-label="Source n"`.

### 3.2 Citation Fly (citation-fly) https://knowns-ui.com/docs/citation-fly — 확인
- 구성: 본문(`[n]` 칩) + 출처 카드 목록(제목 "Sources"). 44rem 이상이면 본문 옆, 미만이면 아래.
- 크기: 칩 `h-[18px] rounded-[5px] px-1 text-[11px] tabular-nums`(활성은 `bg-foreground`), 카드 `rounded-xl border bg-card px-3.5 py-3`, 제목 13px/도메인 12px/발췌 12.5px, 도메인 `max-w-[10rem]`.
- 상태: 선택 카드는 `aria-current` + 더 진한 테두리(색만 아님), 도메인/날짜 메타 줄.
- 상호작용: 칩 선택 시 칩 복사본이 호(arc)로 날아가 카드에 안착(280~560ms 거리 비례, ease-in-out, 최대 1.06배), 카드 1.5% 팝 + 플래시, 전체 인용문과 Back 버튼 열림, Back/Escape로 칩으로 복귀하고 포커스 복원, 새 선택이 비행 중 취소. 축소 모션이면 비행 없이 즉시 표시. 제어형 `active`/`onActiveChange`.
- 접근성: 칩 토글 버튼 `aria-pressed` + `aria-controls`, 카드 `aria-labelledby`.

### 3.3 Tool Call Card (tool-call-card) https://knowns-ui.com/docs/tool-call-card — 확인
- 구성: line 변형 = 한 줄(상태 아이콘, mono 도구명, 요약, 타이머, 펼침 화살표) → 펼치면 인자 JSON, 결과 JSON(각 복사), 오류 + Retry. card 변형 = "누가 누구를 호출" 머리 + 항상 펼침. `ToolCallGroup` = "Used 3 tools · 1 failed · 2.6s" 한 줄.
- 크기: 줄 `min-h-6`/`h-6`, 13px(이름)/12.5px(요약)/12px, 아이콘 16px(`size-4`)와 `size-3.5`, 카드 `rounded-2xl border bg-card`, 줄 안쪽 `px-3 py-2`, 상세 `border-t px-4`, 값 최대 높이 220px 후 페이드 + Show more. 빈 상태 `border-dashed rounded-xl py-6`.
- 상태: running(`animate-spin`, 초 단위 타이머) / success(체크가 그려짐 180ms) / failure(아이콘 한 번 흔들림 280ms, 자동 펼침, `role="alert"`).
- 접근성: `aria-expanded` + `aria-controls`, 상태 `role="img"` aria-label "Running"/"Done", `aria-live="polite"`.

### 3.4 Trace Waterfall (trace-waterfall) https://knowns-ui.com/docs/trace-waterfall — 확인
- 구성: 머리(제목, 필터 All/Errors/Slow, 검색, Critical path 토글) → 시간 축(드래그 줌, 더블클릭 리셋) → 트리 행(호출자별 들여쓰기, 에이전트별 색 막대, 실패는 빨강) → 행 펼침 시 입력/출력/오류 JSON.
- 크기: `rounded-2xl border bg-card`, 행 `h-8`, 막대 `h-4 rounded-[4px]`, 라벨 11/11.5/12px, 축 10.5px, 칩 `h-[18px] rounded-[5px]`, 세로 선 `w-px`.
- 상호작용: 실행 중 막대는 한 시계로 성장(CSS 변수 갱신, React 재렌더 없음), 행 이동 280ms, 슬로우 = p90 초과, 키보드 위/아래 · Enter/Space · 좌/우 접기/펼치기, Escape 또는 0으로 줌 리셋, `virtualizeAbove` 이상이면 가상화.
- 접근성: `role="tree"`/`treeitem` + `aria-level`, `aria-selected`, `aria-expanded`, 축 `role="slider"`(`aria-valuemin/max/now`), `role="region"`, `aria-live`.

### 3.5 Agent Plan (agent-plan) https://knowns-ui.com/docs/agent-plan — 확인
- 구성: 머리(제목, 완료 카운트 "2/5", 접기) → 얇은 진행 막대(`h-[3px]`) → 단계 목록(마커, 제목, 도구 표시, 하위 단계와 경과 시간) → 승인 바(Approve plan / Edit plan).
- 크기: `rounded-[14px] bg-card`(테두리는 box-shadow 고리), 패딩 `px-4`, 단계 `min-h-7 gap-2`, 제목 13.5px/본문 12.5px/보조 11.5px/11px, 마커 `size-4`~`5`, 하위 단계는 `border-l`로 들여쓰기.
- 상태: pending / active / done / skipped / failed. 단계 추가 = 페이드 + 위로 슬라이드(280ms), 삭제 = 페이드 후 언마운트(180ms), 재정렬 = FLIP 슬라이드, 체크가 그려짐 180ms.
- 상호작용: `collapsed`면 요약 한 줄, `onStepToggle`을 넘겼을 때만 마커가 체크박스, `run`에서 task가 같은 id의 단계 상태를 덮어씀.
- 접근성: `role="progressbar"`(`aria-valuenow/max/valuetext`), 마커 `role="checkbox"` + `aria-checked`, `aria-expanded`/`aria-controls`.

### 3.6 Agent Monitor (agent-monitor) https://knowns-ui.com/docs/agent-monitor — 확인
- 구성: 머리(이름, 역할, 모델 로고, 상태 라벨 Idle/Running/Paused/Needs you/Finished/Failed) → 현재 단계 "우물" + 실행 시계 + 비용 → 시간 띠(단계별 막대, `h-1`) → 끝난 단계 목록(도구 로고, 소요 시간) → 권한 요청(정확한 명령을 인라인 코드로, Allow=Enter / Decline=Escape) → Pause/Resume/Cancel/View log(핸들러를 넘길 때만).
- 크기: 카드 `rounded-2xl border bg-card text-[13px]`, 우물/행 `rounded-[8px]`/`[7px]`/`[6px]`, 글자 11.5(대다수)/12/12.5px, 아이콘 `size-3`~`3.5`, 상태 점 `size-1.5`, 접힘 폭 `w-[340px]`/`w-64`, 호박색 경고 테두리 `shadow-[inset_0_0_0_1px_rgb(245_158_11/0.22)]`(다크 `rgb(251_191_36/0.18)`).
- 상호작용: 접힘 280ms ease-out, 띠 막대는 1초마다 성장, 종료 후 280ms 정착, 시계는 paused 동안 정지, 대기 중 셰이머.
- 접근성: `aria-keyshortcuts="Enter"/"Escape"`, `aria-expanded`/`aria-controls`, 비용/단계 aria-label(`Cost ...`, `Step n of m`), `role="group"`.

### 3.7 Agent Fleet (agent-fleet) https://knowns-ui.com/docs/agent-fleet — 확인
- 구성: 헤더 합계("N agents running", `title={null}` 가능) → 에이전트 카드(모델 로고, 작업, 상태, 비용, 시계) 한 열 또는 격자 → 펼치면 하위 에이전트 트리(연결선, 2단계까지 인라인) → 대기 카드에 Approve/Reject, 실패에 Retry/Dismiss → 하위 에이전트 작업은 팝오버(640px 미만은 다이얼로그 시트).
- 크기: 카드 `rounded-xl`/`lg`, 행 `min-h-11`, 글자 13px(압도적)/12.5/13.5/14/15px, 로고 `size-8`/`6`, 아이콘 `size-3.5`~`4`, 간격 `gap-1.5`~`3`.
- 상태: 호버 시 카드 테두리가 진해짐(180ms), 행 호버 틴트(120ms), 트리 열림 시 노드가 왼쪽에서 슬라이드(최대 10개), 라이브 연결선에 빛 패킷 반복. 축소 모션이면 트리는 불투명도만 120ms.
- 접근성: `role="tree"`/`treeitem`, `role="dialog"`, `aria-expanded`/`aria-controls`/`aria-current="page"`, 위/아래/Home/End 이동, Enter/Space 열기.

### 3.8 Live Activity (live-activity) https://knowns-ui.com/docs/live-activity — 확인
- 구성: 캡슐 한 줄(아이콘 또는 아바타, 제목, 오른쪽 값 1개, 상태 점) → 펼치면 본문 + 액션이 아래로 열림. 변형: 경과 시간(초마다 갱신), 단계 이동 표시(마커가 슬라이드), 카운트다운(얇은 눈금 막대가 줄어듦, 0에서 한 번 알림).
- 크기: 캡슐 `rounded-full` / 카드 `rounded-2xl`, `max-w-sm`, 행 `min-h-10`(펼침 `min-h-14`), 아이콘 `size-11`/`8`/`7`/`6`, 제목 13.5px, 값 13px, 보조 12 / 11.5px, 큰 숫자 24px, 단계 하이라이트 `rounded-[14px]`, 강한 그림자 `0_10px_28px_-12px` (다크 `rgb(0 0 0/.45)`).
- 상호작용: 열림 180ms / 닫힘 120ms, 단계 이동 280ms ease-in-out, 실행 중 점 맥박.
- 접근성: `role="progressbar"`(valuemin/max/now), `role="list"`/`listitem`, 현재 단계 `aria-current="step"`, 시계 `aria-label`은 말로 읽히는 시간.

### 3.9 Conversation List (conversation-list) https://knowns-ui.com/docs/conversation-list — 확인
- 구성: 검색 입력 → 그룹(Pinned / Today / Yesterday / Earlier, 빈 그룹 생략) → 행(제목, 시간 11px, 호버 시 더보기 버튼). F2 또는 메뉴로 제자리 이름 변경(최대 120자), Delete로 삭제 요청 후 다음 행에 포커스.
- 크기: `rounded-2xl border bg-card`, 입력 `h-8 rounded-[8px] text-[13px]`, 행 `px-2.5`, 글자 12.5px/11.5px/11px, 빈 상태 `py-6`.
- 상태: 호버/포커스 배경(120ms), 열린 대화 `aria-current="page"`, 필터 결과 없음 "No chats match".
- 접근성: 한 탭 정지(roving), 위/아래/Home/End, Enter 열기, `role="region"`, `role="status"`, 행 액션 aria-label `Actions for ...`.

### 3.10 Clarify Choice (clarify-choice) https://knowns-ui.com/docs/clarify-choice — 확인
- 구성: 질문 → 카드 2~6개(아이콘, 라벨, 흐린 설명, 오른쪽 값) → "Something else" 입력(선택) → 고르면 잠김(고리 + 체크, 나머지 흐려짐, 선택 이름 줄과 Change).
- 크기: `@container rounded-2xl border bg-card p-4 shadow-xs`, 카드 `rounded-xl p-3`, 480px 컨테이너부터 2열, 선택 고리 `shadow-[0_0_0_1.5px_var(--foreground)]`, 글자 13.5/13/12.5/12px, 입력 `h-8 rounded-[9px]`.
- 상호작용: 호버 틴트 120ms, 선택 시 다른 카드 페이드 120ms, 화살표 이동, Enter/Space, 숫자 1~9.
- 접근성: `role="radiogroup"`/`radio` + `aria-checked`, 잠김 `aria-disabled`, `aria-live="polite"`. 에이전트를 직접 실행하지 않고 `onChoose`만 호출(주문이 없는 PBai와 맞음).

### 3.11 Message Actions (message-actions) https://knowns-ui.com/docs/message-actions — 확인
- 구성: 툴바(Copy, Regenerate, 버전 전환 "2/3", 좋아요/싫어요, 더보기 메뉴 안의 Read aloud) → 싫어요 시 이유 칩 + 한 줄 메모 → 전송.
- 크기: 글자 13px, 라벨 `font-semibold`, 이유 선택기 `max-w-md rounded-[8px] px-3 py-2.5`, 이퀄라이저 막대 `w-[2px]`.
- 상태: 복사 후 체크 약 1.5초, 좋아요 아이콘 팝(280ms), 이유 선택기는 위에서 슬라이드(180ms), 재생성 중 스핀, 읽는 중 막대 3개.
- 접근성: `role="toolbar"` 한 탭 정지 + 화살표 이동, `aria-pressed`, 결과는 polite live region.

### 3.12 Chat Composer (chat-composer) https://knowns-ui.com/docs/chat-composer — 확인
- 구성: 첨부 타일 줄(file/image/folder/link, 업로드 막대) → textarea(최대 8행 후 내부 스크롤) → 하단 줄(+ 추가 메뉴, 모델, 권한 모드 ask/auto/full, 연결 앱, 작업 폴더, 받아쓰기, Send/Stop). 에이전트 작업 중 테두리에 빛이 돔.
- 크기: 카드 `max-w-[640px] rounded-2xl`, 입력 14px(보조 13.5/13/11.5px), 버튼 `h-7`~`h-9`, 첨부 칩 `max-w-[140px]`, 배지 `h-[18px] text-[10px]`, 포커스 시 고리 `color-mix(in_srgb,var(--ring)_70%,...)`.
- 상호작용: Enter 전송 / Shift+Enter 줄바꿈 / IME 조합 중 무시, 첨부 타일 4단계 40ms 간격으로 등장(180ms), 제거 시 접힘(120ms), Escape로 받아쓰기 종료.
- 접근성: `aria-label` "Message"/"Send"/"Stop"/"Model"/"Permission mode" 등, `role="listbox"`/`menu`, 받아쓰기 `aria-pressed`, `aria-describedby`(힌트).

### 3.13 Record Header (record-header) https://knowns-ui.com/docs/record-header — 확인
- 구성: 아바타(없으면 이니셜) + 이름(19px semibold) + 단계 배지 + 설명줄 → 태그 → 빠른 액션(Email/Call 링크, Note 버튼; 유효한 주소/번호가 있을 때만) → 핵심 지표 행(`border-t py-3.5`, 소유자 먼저, 한도 초과분은 "+N more" 툴팁). 폰에서는 액션이 이름 아래, 지표 2열.
- 크기: `rounded-2xl border bg-card px-5`, 글자 13px/11.5px, `gap-x-6 gap-y-3`(lg `gap-x-10`).
- 접근성: 태그 `role="group"` aria-label "Tags", 액션 aria-label `Actions for <name>`.

### 3.14 Record Timeline (record-timeline) https://knowns-ui.com/docs/record-timeline — 확인
- 구성: 필터(유형, 사람) → 날짜 그룹(Today/Yesterday, 새 순 또는 옛 순) → 이벤트(유형별 아이콘 `size-7 rounded-full bg-primary/10`, 세로선 `w-px bg-border`, 누가/무엇/상세/시간, 긴 본문은 Show more) → 노트 작성기(Ctrl/Cmd+Enter).
- 크기: 글자 13px/12px, 카드 `rounded-2xl border bg-card p-3`, 빈 상태 `border-dashed rounded-xl px-4 py-8`.
- 상태: 이벤트 없음 / 필터 결과 없음(Clear filters) / 저장 중(버튼 로딩, 입력 잠김) / 저장 실패(텍스트 유지, 빨간 줄, `role="alert"`). 데이터와 시계는 밖에서 주입.

### 3.15 Activity Feed (activity-feed) https://knowns-ui.com/docs/activity-feed — 확인
- 구성: 헤더(미확인 개수, Mark all read) → 유형 탭 + 개수 → Everyone/People/Agents 분할 선택 → 날짜별 고정 머리글(Today/Yesterday) → 행(유형 배지 아이콘, 본문 13px, 상대 시간 12px, 안 읽음 점) → 펼치면 스니펫과 diff/도구/텍스트 상세 + Open 버튼. 스크롤 중 도착한 항목은 "N new updates" 알약 뒤에 보관.
- 크기: 카드 `rounded-2xl border bg-card`, 행 `px-4 py-2.5`~`3`, 탭 `h-7`, 입력 `h-8 rounded-[8px]`, 아바타 `size-[18px]`, 구분 `border-b`, 빈 상태 `py-14 px-6`, 알약 `bg-card/95`.
- 상호작용: Mark all read는 최대 4단계 40ms 간격으로 점이 회색으로(180ms), 행 열림은 즉시.
- 접근성: `role="tablist"`/`tab` + `aria-selected`, `aria-expanded`/`aria-controls`, `role="status"`, `aria-live="polite"`.

### 3.16 Area Trend Card (area-trend-card) https://knowns-ui.com/docs/area-trend-card — 확인
- 구성: 머리(아이콘 `size-8 rounded-[9px]`, 제목 14px) → 큰 수치(36px semibold, 증감) → 기간 선택(`aria-label="Period"`) → 영역 차트(쌓기 / 겹치기 / 비율, 선 아래 은은한 그라디언트) → 범례(`aria-label="Series"`).
- 크기: `rounded-2xl border bg-card p-5`, 글자 36px(수치)/14px/13px/12.5px, 범례 `gap-x-4`, 점 `size-2 rounded-[3px]`.
- 상호작용: 밴드/선/범례 항목에 포인터를 올리면 나머지가 어두워지고(120ms) 헤드라인이 그 계열 합계로 구르며 바뀜(280ms), 기간 변경 시 영역이 새 데이터로 트윈(280ms ease-in-out). `goodWhen="down"`이면 하락이 초록.
- 접근성: 헤드라인과 포커스된 계열을 `aria-live="polite"` + `aria-atomic`로 읽음, 차트 자체의 키보드 툴팁과 데이터 표 유지.

### 3.17 Context Window (context-window) https://knowns-ui.com/docs/context-window — 확인
- 구성: 제목과 총합(28px) → 막대(시스템/도구/기록/파일/출력 예약, 예약분은 빗금) → 임계값 표기(warnAt 0.8, fullAt 0.95) → 범례 행(호버 시 해당 구간 강조, 파일별 목록과 x 제거) → Compact 버튼. 변형: 셀 격자(`cellTokens`당 한 칸), `variant="ring"` 작은 도넛.
- 크기: `@container rounded-2xl border bg-card p-4`, 총합 28px, 글자 13.5/13/12.5/12px, 구간 `rounded-[3px]`, 점 `size-2`/`2.5`, 범례 `min-h-7`.
- 상태: ok / warn / full / over, Compact는 ok에서 조용하고 warn부터 강조, 압축 중 스핀. 셀은 280ms 시차 색 변경, 링 280ms.
- 접근성: 차트 `role="img"` + aria-label, `aria-expanded`, `aria-live="polite"`, 제거 버튼 `Remove <label>`.

### 3.18 Thinking State (thinking-state) https://knowns-ui.com/docs/thinking-state — 확인 (무료)
- 구성: 헤더 버튼(점 또는 indicator, 실행 중 제목은 셰이머, 끝나면 "Thought for 12s"/"Stopped after"/"Failed after") → 본문: 단계 목록(레일 아이콘 kind=think/search/read/tool/step, 제목, 흐린 detail, 출처 칩 최대 4개 + "+N") → 스트리밍 추론 텍스트(3줄, Show more).
- 크기: 패널은 얇은 프레임 `rounded-xl px-3.5 py-2.5` + 1px 고리 그림자, 제목 13px, 본문 12.5px, 보조 11.5px, 출처 칩 `h-5.5 rounded-md px-1.5 max-w-44`, 상태 점 `size-1.5`, 단계 아이콘 `size-3`~`3.5`, `variant="compact"`는 프레임 없음.
- 상호작용: 생각 중 열림, 완료 시 자동 접힘(`collapseOnDone`), 새 단계 `kn-rise` 슬라이드, 접힘 180ms, 새 단계 제목을 1.5초에 한 번만 스크린 리더에 알림.
- 접근성: 헤더 `aria-expanded` + `aria-controls`, 단계 `aria-label="Steps"`, 출처 `aria-label="Sources for <step>"`, `aria-live="polite"`.

### 3.19 템플릿 App Dashboard (template-app-dashboard) https://knowns-ui.com/templates/template-app-dashboard , https://knowns-ui.com/docs/template-app-dashboard — 확인(무료)
- 구성: App Shell(워크스페이스 전환, 내비, 상단바 검색 · 알림 · 사용자 메뉴, 사이드바 하단 사용량 카드) → 페이지 머리(인사, 라이브 배지, 에이전트 상태 한 줄, Invite/New run) → 3칸 지표 띠(스파크라인) → AgentFleet(내 확인이 필요한 에이전트) → 승인 카드, 모델별 지출, 최근 활동.
- 크기: 본문 `max-w-6xl`, 카드 `rounded-xl border bg-card p-4 sm:p-5`, 큰 수치 24px, 제목 15px, 보조 12 / 12.5px. 섹션 `aria-labelledby="dash-*"`.
- 데이터는 파일 맨 위 배열(데모 값), `layout="page"|"fill"`, `embedded`로 landmark 제거. 의존: app-shell, agent-fleet, approval-prompt, chart, progress, status-dot, user-menu.

### 3.20 템플릿 Docs Site (template-docs-site) https://knowns-ui.com/templates/template-docs-site — 확인(무료)
- 구성: 홈(큰 헤드라인 34/44px, Cmd K 검색 버튼, 카테고리 카드 3개) ↔ 문서 페이지(섹션 사이드바, 브레드크럼 머리, 목차, 이전/다음, 설치 단계, 패키지 매니저 탭 코드 블록, 콜아웃). 본문 `max-w-5xl`, 전체 `max-w-[1440px]`, 제목 20px, 본문 14~15.5px, 코드 `font-mono`.
- PBai에는 직접 쓸 곳이 적고, 사이드 목차 + 이전/다음 구조만 근거 노트 문서형 화면에 참고. 미확인: 사이드바 폭 px.

## 4. Pro 후보 (공개 docs 페이지 설명만 읽음. 소스 · 코드 탭 · 설치는 열지 않음)
출처는 모두 `https://knowns-ui.com/docs/<slug>`, 각 페이지에 "Pro ... is part of Knowns UI Pro" 확인.

| 항목 | 보여 주는 것과 동작 (공개 설명 기준) |
|---|---|
| Citations (citations) | 답변 속 `[n]` 인라인 칩이 인용한 구절을 미리 보여 주고 일치한 부분을 표시, 아래에 번호 붙은 접이식 출처 목록이 있어 칩을 누르면 목록으로 스크롤되며 깜빡임. 스트리밍 중에도 동작하고 완성된 답은 JS 없이도 읽힘. 같은 URL/파일 쪽은 병합. 출처 종류별 자체 글리프(로고 없음). |
| Grounded Answer (grounded-answer) | 문장마다 근거 마커. 마커에 호버/포커스하면 그 문장과 출처가 밝아지고 출처 미리보기 카드, 클릭하면 인용 구절이 문단 아래로 펼쳐지며 겹치는 단어가 표시됨. 출처 칩 호버 시 그 출처가 뒷받침하는 모든 문장이 밝아짐. 하단에 "얼마나 근거가 있는가"(coverage) 줄, 스트리밍 중에는 "backed so far". |
| Agent Inbox (agent-inbox) | 에이전트가 사람을 기다리는 모든 것을 한 큐로: 왼쪽 목록, 오른쪽 열린 항목, 일반 응답용 단축키, 일괄 처리, 전송 전 실행 취소(기본 5초, Z). 종류 approval/question/diff/failure/custom, 에이전트 · 종류 · 긴급도로 묶기/거르기, 안 읽음 점. |
| Run Trace (run-trace) | 한 실행의 모든 호출을 한 시간 축에 놓고 옆 레일에 에이전트별 상태 · 지금 하는 일 · 비용을 보여 줌(도움이 필요한 쪽 먼저). 에이전트를 고르면 그 호출만 필터, 같은 것을 다시 누르면 해제. 900px 이상에서 왼쪽 열. |
| Agent Memory (agent-memory) | 에이전트가 사용자/프로젝트에 대해 기억하는 것, 출처와 어느 실행이 썼는지. 검색, 범위(user/project/session) 필터, 제자리 편집(Enter 저장), 고정, 하나 또는 출처 전체 잊기 + 실행 취소 바. "Used 4 times"는 "Why was this used?"로 연결. 좁은 패널용 compact 변형. |
| Cost Meter (cost-meter) | 실행 중 비용을 보여 줌. 달러와 토큰이 오도미터처럼 바뀐 자리만 굴러감, 최근 2초 기준 속도, 입력/캐시/출력 분할, 예산선(80%에서 호박색, 초과 시 빨강). 끝나면 숫자 유지. 4자리(1달러 미만)/3자리/2자리 표기. |
| Knowledge Sources (knowledge-sources) | 에이전트가 검색할 수 있는 것 관리: 업로드/커넥터, 인덱싱 진행, 조각 수, 마지막 동기화, 실패 이유. 상태마다 신호 하나(준비=일반 글자, 인덱싱=진행 막대, 대기/일시정지=회색 배지, 실패=빨간 배지 + 사유 + Retry). 행을 색으로 칠하지 않음. |
| Thinking State | 무료로 확정되어 3.18로 이동. 단 "matrix" 픽셀 12패턴 변형만 Pro. |
| 템플릿 Agent Team Brief | 자율 에이전트 팀의 아침 브리핑: 사람만 내릴 수 있는 결정 큐, 재사용/설치/제작/채용 사다리의 격차, 자율 스위치가 있는 팀 명단과 시험 중 에이전트. 결정마다 `onDecide`, 비용은 "overnight" 같은 기간과 함께 표기. |
| 템플릿 Finance Overview | 개인/작은 스튜디오 돈 대시보드: 사이드바에 계좌 · 잔액 · 저축 목표, 총잔액 30/90일 점 줄, 남은 예산, 납부 표시 가능한 고지서/고정비, 일별 지출과 범주별 도넛. 데모는 가상 스튜디오 USD. |

## 5. Knowns 테마 토큰 (다크) — 출처 https://knowns-ui.com/docs/color (확인), https://knowns-ui.com/docs/theming (확인)
핵심 발견: 무료 저장소(`registry.json`의 knowns-core, 모션만)에는 색 CSS 파일이 없다. 색은 shadcn 표준 변수를 사용자의 theme에서 받는 방식이고, 문서가 보여 주는 기본값이 아래 값이다. 사이트 자체 CSS 원본은 못 봄(미확인). 다크 전환은 `.dark` 클래스 + `@custom-variant dark (&:is(.dark *));`, 사이트는 `kn-theme` 쿠키(light/dark), 쿠키 없으면 시스템 설정.
hex는 oklch를 sRGB로 직접 변환한 근사치(내 계산).

| 토큰 | 다크 값 | hex 근사 | 라이트 값(참고) |
|---|---|---|---|
| --background | oklch(0.145 0 0) | #0a0a0a | oklch(1 0 0) |
| --foreground | oklch(0.985 0 0) | #fafafa | oklch(0.145 0 0) |
| --card | oklch(0.185 0 0) | #131313 | oklch(1 0 0) |
| --card-foreground | oklch(0.985 0 0) | #fafafa | oklch(0.145 0 0) |
| --popover | oklch(0.205 0 0) | #171717 | oklch(1 0 0) |
| --popover-foreground | oklch(0.985 0 0) | #fafafa | oklch(0.145 0 0) |
| --muted | oklch(0.269 0 0) | #262626 | oklch(0.97 0 0) |
| --muted-foreground | oklch(0.708 0 0) | #a1a1a1 | oklch(0.52 0 0) |
| --border | oklch(1 0 0 / 10%) | 흰색 10% 불투명 | oklch(0.922 0 0) |
| --input | oklch(1 0 0 / 15%) | 흰색 15% | oklch(0.922 0 0) |
| --ring | oklch(0.556 0 0) | #737373 | oklch(0.708 0 0) |
| --primary | oklch(0.922 0 0) | #e5e5e5 | oklch(0.205 0 0) |
| --primary-foreground | oklch(0.205 0 0) | #171717 | oklch(0.985 0 0) |
| --kn-accent / --kn-accent-foreground | var(--primary) / var(--primary-foreground) (조상에 덮어쓰면 그 영역만 재색칠) | - | 동일 |
| --chart-1~5 (라이트/다크 동일) | 0.585 0.2 277 / 0.62 0 0 / 0.66 0.14 160 / 0.74 0.15 75 / 0.62 0.19 20 | #6367ef / #868686 / #23ac74 / #e19b1b / #e14754 | 동일 |

상태색(문서는 Tailwind 팔레트라고 명시, 테마 변수가 아님). 다크에서 글자 = 300 단계, 배경/점 = 500 단계:
- sky(정보): 글자 oklch(82.8% 0.111 230.318) #74d4ff, 채움 oklch(68.5% 0.169 237.323) #00a6f4
- emerald(성공): 글자 oklch(84.5% 0.143 164.978) #5ee9b5, 채움 oklch(69.6% 0.17 162.48) #00bc7d
- amber(경고): 글자 oklch(87.9% 0.169 91.605) #ffd230, 채움 oklch(76.9% 0.188 70.08) #fe9a00
- red(오류): 글자 oklch(80.8% 0.114 19.571) #ffa2a2, 채움 oklch(63.7% 0.237 25.331) #fb2c36
- 소스 쪽 상태 글자(status.ts, 확인): idle `text-muted-foreground`, busy `indigo-400`, blocked(Needs you) `amber-400`, failed `red-400`, finished `emerald-400`(다크). 톤 이름: neutral/accent/success/warning/danger(tone.ts).
- 에이전트 색 팔레트(status.ts): #6366f1, #0ea5e9, #8b5cf6, #14b8a6, #ec4899, #06b6d4, #3b82f6. 작은 글자 대비 4.5:1 보장 로직(readableInk) 있음.

radius: 문서 "고정된 8, 12, 16px" 계열(컴포넌트 안은 `rounded-xl`=12 / `rounded-2xl`=16 / `[8px]` 등). `--radius`는 사용자 자신의 shadcn 컴포넌트에만 적용.
글꼴: 페이지 글꼴을 그대로 쓰고 코드/숫자는 Tailwind `font-mono`. `--font-sans`, `--font-mono`만 설정하면 됨. 기본 글꼴 이름은 제시되지 않음(미확인).
모션 토큰(knowns-core의 `:root`, 확인): 위 "공통 규칙" 참고, 추가로 `--kn-dur-celebrate 760ms`, `--kn-ease-glide`/`--kn-dur-glide 410ms`, `--kn-ease-pop`/`--kn-dur-pop 670ms`. 키프레임: kn-breathe(점 6px 맥박), kn-rise(6px 위로), kn-shimmer, kn-sweep, kn-word(blur 3px에서 선명), kn-pop(0.92→1), kn-fall, kn-fade-in/out.

## 6. PBai 매핑 표

| Knowns 항목 | 무료/Pro | PBai에서 쓸 곳 | 가져올 것 | 바꿀 것 |
|---|---|---|---|---|
| AI Answer | 무료 | 가운데 근거 노트의 몸체(결론 제목, 문장, 출처 pill) | 단계 접힘, 출처 pill + "+N", 인용 호버 미리보기, 단어 페이드, 상태(thinking/streaming/done/error) | 감정/좋아요 영역 삭제, 문장 라벨 4종(관측/계산/해석/확인 불가) 칩 추가, 인용 `[n]`을 "숫자 근거 칩"(누르면 원본 위젯)으로 |
| Citation Fly | 무료 | 근거 칩을 누르면 오른쪽 위젯의 근거 카드로 날아가 강조 | 호 이동 + 도착 팝 + Back/Escape 복귀 + 포커스 복원, `aria-controls`/`aria-current` | 출처 카드를 "원자료 행/차트 구간/보유 행"으로 교체, 두 패널이 항상 보이도록 레이아웃(44rem 규칙 대신 고정 분할) |
| Tool Call Card | 무료 | 에이전트가 쓴 API 조회(토스 · 한국투자) 호출 기록 | 한 줄 접힘, 인자/결과 JSON 복사, 오류 시 자동 펼침, 그룹 요약 "Used 3 tools"(도구 로고는 가져오지 않음) | 도구 로고 대신 자체 글리프, 인자에서 계좌번호 · 토큰 가림, 주문 도구 없음 표시, 숫자를 근거 칩 링크로 |
| Trace Waterfall | 무료 | 근거 노트의 "어떻게 계산했나" 상세 화면, 에이전트 간 호출 추적 | 시간 축, 에이전트별 색 막대, 키보드 트리, 슬로우/에러 필터 | 기본 숨김(고급), 사이즈 줄이기 |
| Agent Plan | 무료 | 에이전트가 이번 컨설팅에서 할 조사 단계 | 상태 5종, 진행 막대 `h-[3px]`, 하위 단계, 접기 | Approve/Edit plan 승인 영역은 제거(주문 없음; 필요하면 "이 가정으로 진행" 확인으로) |
| Agent Monitor | 무료 | 왼쪽 에이전트 레일의 한 에이전트 카드 상세 | 이름/역할, 상태 라벨, 현재 단계, 비용 · 시계, 접힘 한 줄 | 모델 로고 제거(자체 글리프 또는 이니셜, 로고 상업 사용 금지 문구), 권한 요청(Allow/Decline) 제거, 비용은 토큰/원화로 |
| Agent Fleet | 무료 | 왼쪽 에이전트 레일 전체 | 합계 헤더, 카드 목록, 하위 에이전트 트리, 상태점 · 키보드 이동(모델 로고는 가져오지 않음) | 모델 로고 대신 이니셜/자체 글리프, Approve/Reject 대신 "알림 묶음" 확인/무시, 연결선 애니메이션은 절제 |
| Live Activity | 무료 | 레일 상단의 "지금 조회 중" 캡슐, 시세 갱신 카운트다운 | 캡슐 + 펼침 카드, 경과/카운트다운 | 아이콘/아바타는 자체 글리프 |
| Conversation List | 무료 | 과거 컨설팅 노트 목록(Pinned/Today/Earlier) | 그룹 · 검색 · F2 이름 변경 · roving 포커스 | "대화"를 "노트"로, 종목/날짜 메타 추가 |
| Clarify Choice | 무료 | 에이전트가 되묻는 모호함(종목 이름, 기간 선택) | 라디오 카드, 숫자 키, 잠김 후 Change | 카드 안에 종목 코드/시장 표기 |
| Message Actions | 무료 | 근거 노트 하단 액션(복사, 다시 분석, 노트에 고정) | 툴바 roving, 복사 체크, 버전 전환 "2/3" | 좋아요 대신 "근거 불충분 표시", Read aloud 제거 |
| Chat Composer | 무료 | 에이전트에게 질문 입력창 | 자동 높이, IME 안전 Enter, Stop 전환, 작업 중 테두리 빛 | 권한 모드 · 폴더 · 앱 연결 제거, 종목/계좌 맥락 칩만 |
| Record Header | 무료 | 오른쪽 위젯의 종목/계좌 헤더(종목명, 시장 배지, 핵심 지표 행) | 헤더 + 배지 + 핵심 지표 행 + "+N more" | Email/Call 제거, 지표를 시세 · 보유 수량 · 평가손익으로 |
| Record Timeline | 무료 | 종목별 공시/이벤트/내 메모 타임라인 | 날짜 그룹, 유형 필터, 빈 상태, 노트 작성기 | 유형을 공시/배당/실적/내 메모로, 노트 작성 시 조회 전용 원칙 유지(로컬 저장) |
| Activity Feed | 무료 | 레일의 "알림 묶음"(가격 알림, 조회 실패, 에이전트 결과) | 날짜 고정 머리글, 탭 + 개수, 안 읽음 점, Mark all read, "N new updates" 알약 | People/Agents 구분을 에이전트별 필터로 |
| Area Trend Card | 무료 | 오른쪽 위젯의 평가금액/종목 추이 차트 | 큰 수치 + 증감, 호버 시 헤드라인 변경, 기간 선택, 범례, 접근성 읽기 | 한국 관례 색(상승 빨강/하락 파랑)으로 `goodWhen` 대신 별도 색 매핑, 근거 구간 강조(선택 구간 밴드) 추가 |
| Context Window | 무료 | 에이전트가 읽은 자료량/컨텍스트 사용 표시(레일 하단, 선택) | 구간 막대, 임계 표기, ring 변형 | 선택 기능. 비용 표시 우선순위 낮음 |
| Thinking State | 무료(뒤집힘) | 에이전트 답변 전 "조사 중" 패널 | 헤더 버튼 + 단계 레일 + 출처 칩(favicon/로고 없이 도메인 글자) + "Thought for 12s" 요약 | 단계 종류에 "계좌 조회/시세 조회" 추가, 추론 텍스트는 기본 숨김 |
| App Dashboard 템플릿 | 무료 | 전체 3열 셸의 구조(사이드바 + 상단바 + 지표 띠 + 카드 격자) | App Shell 구조, 지표 띠, 카드 `rounded-xl p-4`, `layout="fill"` 개념 | 3열(레일 / 노트 / 위젯)로 재구성, 사이드바 사용량 카드 제거 |
| Docs Site 템플릿 | 무료 | 근거 노트 문서형 읽기 화면(목차, 이전/다음) | 목차 + 이전/다음 pager 구조 | 필요 시만; 홈/검색 부분은 쓰지 않음 |
| Citations | Pro | 노트 하단 근거 목록 | (구조 아이디어만) `[n]` 칩 → 번호 목록 스크롤 + 깜빡임, 일치 구절 표시 | 자체 구현: 공개 설명대로 칩 클릭 시 목록/위젯 이동 + 하이라이트 |
| Grounded Answer | Pro | 문장별 근거 연결(핵심 UX) | (자체 구현) 문장 ↔ 출처 호버 양방향 하이라이트, "근거로 뒷받침된 비율" 줄 | 우리 4라벨(관측/계산/해석/확인 불가)로 대체: 관측/계산만 근거 필수, 해석은 근거 목록, 확인 불가는 표시 |
| Agent Inbox | Pro | 레일의 알림/되묻기 큐 | (자체 구현) 목록 + 상세, 전송 전 실행 취소, 키보드 응답 | 조회 전용이므로 승인 대신 "확인함/나중에" 정도로 축소 |
| Run Trace | Pro | 에이전트 레일 + 호출 시간 축 연동 | (자체 구현) 에이전트 선택 시 호출 필터 | 무료 Trace Waterfall + Fleet 조합으로 거의 대체 가능 |
| Agent Memory | Pro | 에이전트가 기억하는 투자 성향/제약 | (자체 구현) 범위별 목록, 고정, 잊기 + 취소, "왜 사용됐나" | 개인 정보 취급 주의, 로컬 저장, 근거 노트와 링크 |
| Cost Meter | Pro | API/토큰 비용 표시 | (자체 구현) 오도미터, 입력/캐시/출력 분할, 예산 80% 경고 | 원화 표기, 한국투자 API 호출 한도(rate)도 별도 미터 |
| Knowledge Sources | Pro | 연결된 데이터원(토스, 한국투자, 공시) 상태 | (자체 구현) 상태당 신호 하나(빨강은 실패만), 재동기화 | 증권사 로고 없이 이름 글자/자체 글리프, "커넥터"를 증권사 연결로, 동기화 시간 + 실패 사유 + Retry |
| Agent Team Brief 템플릿 | Pro | 아침 브리핑 첫 화면 | (자체 구현) 내 결정 큐 + 팀 명단 + 지출 요약 구조 | 결정 = 확인해야 할 경고, 주문 없음 |
| Finance Overview 템플릿 | Pro | 자산 개요 화면 | (자체 구현) 총자산 30/90일 점 줄, 범주별 도넛, 예산 | 투자 자산 구성(종목/섹터) 도넛으로 |

## 7. 확인하지 못한 것
- 라이선스 · 약관 · docs 페이지 문구는 WebFetch가 돌려준 추출 결과(요약 포함) 기준. 원문 전체는 아님.
- Pro 항목의 소스 · 코드 탭은 의도적으로 열지 않음. Pro 설명은 docs 페이지의 props/설명 텍스트 앞부분만 읽음.
- 이 조사에서 실제 렌더링(브라우저)으로 본 것은 없다. 크기는 Tailwind 클래스 빈도 집계(`rounded-2xl`, `text-[13px]` 등)와 문서 텍스트로 요약했고, 부분별 정확한 좌표는 컴포넌트마다 소스에서 다시 확인해야 한다.
- 사이트 자체의 다크 테마 CSS 원본, 기본 글꼴 이름, App Shell(사이드바 폭 등)의 상세 사양은 미확인(App Shell은 지정 목록 밖이라 소스를 읽지 않음).
- PBai 쪽 프런트엔드 스택(React/Tailwind 버전 등)은 확인하지 않음.
