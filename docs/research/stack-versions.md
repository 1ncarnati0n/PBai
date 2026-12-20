# 스택 버전 조사

- 조회일: 2026-12-20
- 출처: npm, Go proxy, Homebrew API, GitHub 저장소 원문
- 확인 수준 표기:
  - 원문: 레지스트리나 저장소 파일을 직접 조회
  - 요약: 문서나 검색 결과 일부만 확인
  - 미확인: 확인하지 못함
- 미확인 항목은 뼈대를 만들 때 실제로 돌려 보고 이 문서를 고친다.

## 웹

| 항목 | 버전 | 라이선스 | 설계 영향 | 확인 |
|---|---|---|---|---|
| svelte | 5.62.0 | MIT | Kit 3의 peer는 `^5.57.1` 이상이다. | 원문 |
| @sveltejs/kit | 3.5.3 | MIT | Kit 3.x가 현재 latest다. peer는 vite ^8.0.12, TS ^6 또는 ^7.1, vite-plugin-svelte ^7이다. | 원문 |
| adapter-static | 4.0.1 | MIT | peer가 kit ^3이다. README에 "fallback 페이지로 SPA 가능"이라고 나온다. 옵션 철자(`fallback: '200.html'` 등)와 `ssr=false`는 직접 확인하지 못했다. | 요약 |
| TypeScript | 7.1.2 | Apache-2.0 | 아래 주의 목록에 따로 정리했다. | 원문 |
| Vite | 8.4.4 | MIT | Kit 3은 Vite 8을 요구한다. vitest 5도 vite 8을 허용한다. | 원문 |
| tailwindcss | 4.3.5 | MIT | v4다. | 원문 |
| shadcn-svelte | 1.8.2 | MIT | peer는 svelte ^5다. Tailwind v4 요구 여부는 문서 페이지에서 확인하지 못했다. | 부분 |
| bits-ui | 2.24.3 | MIT | peer는 svelte ^5.33 이상이다. v2가 Svelte 5 전용이다. | 원문 |
| dockview-core | 8.11.1 | MIT | 프레임워크 무관 코어다. 저장소 `packages/`에 angular, react, vue, `dockview`, core, enterprise가 있고, Svelte 공식 바인딩은 없다. | 원문 |
| dockview | 8.11.1 | MIT | `dockview-core`만 의존하는 래퍼 패키지다. 저장소 구조상 React 쪽 패키지로 보이지만 확인하지 못했다. | 부분 |
| dockview-svelte | 1.0.2 | MIT | 제3자 패키지(eddow)다. `dockview ^8.2`에 의존하고 peer는 svelte ^5다. 공식이 아니라서 이 패키지는 피하고 `dockview-core`를 직접 감싸는 편이 안전하다. | 원문 |
| dockview 레이아웃 직렬화 | - | - | 소스에 `toJSON(): SerializedDockview`와 `fromJSON(data)`가 있다. `fromJSON`에는 `reuseExistingPanels` 옵션도 있다. | 원문 |
| lightweight-charts | 5.4.0 | Apache-2.0 | 메이저는 v5다. NOTICE 조건은 아래 별도 항목에 있다. panes, series primitives, custom series 지원은 확인하지 못했다. | 부분 |
| @tanstack/svelte-query | 6.4.12 | MIT | peer는 svelte ^5.25 이상이다. | 원문 |
| @tanstack/svelte-table | 9.3.2 | MIT | peer는 svelte ^5다. v9가 latest다. 이전 v8과 API가 다르다. | 원문 |
| @tanstack/svelte-virtual | 3.14.4 | MIT | peer에 Svelte 5가 포함된다. | 원문 |
| openapi-typescript | 7.13.0 | MIT | peer가 `typescript ^5.x`다. TS 7.1과 어긋난다. | 원문 |
| openapi-fetch | 0.17.0 | MIT | peer 의존성은 없다. | 원문 |
| Vitest | 5.1.2 | MIT | vite ^6.4, ^7, ^8을 허용한다. | 원문 |
| Playwright (@playwright/test) | 1.66.1 | Apache-2.0 | 특이사항은 없다. | 원문 |
| ECharts | 6.1.0 | Apache-2.0 | 6.x가 latest다. | 원문 |

lightweight-charts의 attribution 조건은 저장소 README와 NOTICE에서 확인했다.
- 제품 사용자에게 보이는 페이지에 NOTICE의 문구와 `https://www.tradingview.com/` 링크를 넣어야 한다.
- NOTICE 문구는 "TradingView Lightweight Charts™, Copyright (с) 2025 TradingView, Inc. https://www.tradingview.com/"이다.
- 차트 옵션 `attributionLogo`를 켜면 링크 요건이 충족된다. 이 옵션은 README가 직접 안내한다.
- 로컬호스트 단일 사용자 앱이어도 "available to your users" 문구는 그대로 적용된다. 예외 조항은 찾지 못했다.

## 서버

| 항목 | 버전 | 라이선스 | 설계 영향 | 확인 |
|---|---|---|---|---|
| Go | 1.27.5 (brew `go`) | BSD-3 | go.dev JSON 조회는 실패했다. Homebrew 포뮬러 기준으로만 확인했다. | 부분 |
| chi v5 | v5.5.0 | MIT | 특이사항은 없다. | 원문 |
| huma v2 | v2.41.0 | MIT | go.mod가 `go 1.26.10`을 요구한다. | 원문 |
| huma 오프라인 내보내기 | - | - | 공식 문서에 `api.OpenAPI().YAML()`을 출력하는 `openapi` 서브커맨드 예제가 있다. 서버를 띄우지 않고 내보낼 수 있다. 3.1 JSON과 YAML, 3.0.3도 서빙한다. | 원문 |
| huma Problem Details | - | - | 이 항목은 확인하지 못했다. | 미확인 |
| coder/websocket | v1.8.17 | ISC | go 1.26이 필요하다. | 원문 |
| modernc.org/sqlite | v1.64.0 | BSD-3 (LICENSE 확인) | 순수 Go이고 go 1.26이 필요하다. pkg.go.dev에 `_pragma=foreign_keys(1)` 형식 예가 있고, `_pragma` 값은 문장 하나여야 한다. 따라서 `_pragma=journal_mode(WAL)`과 `_pragma=busy_timeout(5000)`처럼 여러 번 반복해서 쓴다. WAL 예시는 직접 보지 못했다. | 요약 |
| sqlc | v1.31.1 (brew `sqlc`) | MIT | engine `sqlite`를 지원한다. 열린 sqlite 이슈가 다수 있다. | 원문 |
| goose v3 | v3.30.2 (brew `goose`) | MIT 추정 | GitHub API는 NOASSERTION으로 판정했다. LICENSE 본문은 보지 않았다. | 부분 |
| goose embed FS + Up | - | - | 이 항목은 확인하지 못했다. | 미확인 |
| caarlos0/env | v11.4.2 | MIT | import 경로는 `/v11`이다. | 원문 |
| go-talib | 2026-06-17 pseudo-version | MIT | README에 "A pure Go port of TA-Lib"이라고 나온다. cgo는 없다. 테스트 비교용으로만 python + TA-Lib을 쓴다. 버전 태그가 없어서 pseudo-version으로 고정해야 한다. 마지막 푸시가 2026-06이다. | 원문 |
| shopspring/decimal | v1.6.0 | MIT 추정 | GitHub API가 "Other"로 판정했다. LICENSE 본문은 보지 않았다. | 부분 |
| Gonum | v0.18.0 | BSD-3 | 특이사항은 없다. | 원문 |
| log/slog | Go 표준 | - | 확인할 것이 없다. | - |
| robfig/cron v3 | v3.0.1 (2020-01) | MIT | 마지막 푸시가 2024-07이라 사실상 유지보수가 멈춘 상태다. | 원문 |

sqlc와 goose의 연동은 sqlc 공식 문서(`docs/howto/ddl.md`)에서 확인했다.
- sqlc는 goose 마이그레이션 파일을 스키마로 읽는다. 문서에 goose 섹션이 있다.
- 파일은 사전순으로 파싱한다. 숫자 파일명을 쓰면 순서에 주의해야 한다.
- `-- +goose Up`과 `-- +goose Down` 주석을 인식한다.

sqlc sqlite의 알려진 제약은 열린 이슈 제목에서 확인했다.
- `RETURNING` 별칭이 생성되는 컬럼 이름에 반영되지 않는다.
- `CREATE TABLE ... AS SELECT`가 컬럼 없는 테이블로 처리된다.
- `ON CONFLICT`를 여러 개 쓰거나 다중 컬럼 대입을 쓰면 문제가 있다.
- INTEGER와 REAL이 섞인 연산의 타입 추론이 부정확하다.
- 슬라이스 바인딩과 `LIMIT ? OFFSET ?`의 파라미터 이름 추론에 문제가 있다.
- 결론적으로 생성 쿼리에서 이런 문법은 피하는 것이 안전하다.
- 이슈 제목만 봤다. 일부는 이미 수정 PR로 올라온 상태일 수 있다.

## AI와 도구 설치

| 항목 | 버전 | 라이선스 | 설계 영향 | 확인 |
|---|---|---|---|---|
| Anthropic Go SDK (v2) | v2.25.0 | Apache-2.0 | 모듈 경로가 `github.com/anthropics/anthropic-sdk-go/v2`이고 go 1.25 이상이다. | 원문 |
| Anthropic Go SDK (v1) | v1.84.0 | Apache-2.0 | 구 라인이다. 새로 시작하면 쓰지 않는다. | 원문 |
| SDK 기능 | - | - | 저장소에 tool-runner, tools-streaming, message-streaming, structured-outputs 예제가 있다. 스트리밍, tool use, 구조화 출력이 모두 지원된다. 구조화 출력은 `Beta.Messages`의 `OutputConfig.Format`(구조체 포인터를 스키마로 전달) 형태다. 이 예제가 정식 API인지 베타인지는 미확인이다. 모델 상수 `ModelClaudeSonnet5_5`는 예제에서 확인했다. | 원문 |
| Homebrew | go 1.27.5, sqlc 1.31.1, goose 3.30.2 | - | 포뮬러 이름은 `go`, `sqlc`, `goose`이고 세 개 모두 설치 가능하다. | 원문 |

## 명세와 어긋나거나 주의할 것

1. **TypeScript 7.1과 openapi-typescript 충돌.** Kit 3의 peer는 TS `^6 || ^7.1`이다. openapi-typescript 7.13의 peer는 `^5.x`다. 옵션은 세 가지다.
   - TS를 6.x에 고정한다. 그래도 openapi-typescript의 peer `^5.x`와는 맞지 않는다.
   - peer 경고를 무시하고 `overrides`나 `--legacy-peer-deps`를 쓴다.
   - openapi-typescript의 next(7.0.0-rc.1)나 다른 생성기를 검토한다. 이 중 무엇이 안전한지는 확인하지 못했다.

   npm 설치에서 실제로 오류가 나는지 확인하는 작업을 첫 스프린트에 넣는 것이 좋다.
2. **Anthropic Go SDK는 v2 경로.** 구 라인 v1.84.0이 아니라 `.../anthropic-sdk-go/v2`(v2.25.0)를 써야 한다. 구조화 출력은 Beta 네임스페이스에 있다.
3. **Go 요구 버전이 높다.** huma는 1.26.10, coder/websocket은 1.26, modernc sqlite와 goose는 1.26.0이 필요하다. brew의 Go 1.27.5면 충족한다. 툴체인 버전은 `go.mod`에 명시해야 한다.
4. **dockview에 Svelte 공식 바인딩이 없다.** `dockview-core`를 직접 감싸는 Svelte 컴포넌트를 만들어야 한다. 제3자 `dockview-svelte`(1.0.2)가 있지만 공식이 아니다.
5. **@tanstack/svelte-table은 v9.** 이전 세대(v8)와 API가 다르다. 예제와 블로그를 그대로 따르면 안 된다.
6. **Kit 3, Vite 8, vite-plugin-svelte 7이 한 묶음.** 버전이 서로 맞물려 있어서 하나만 올리거나 내릴 수 없다.
7. **lightweight-charts attribution은 필수.** 로컬 단일 사용자라도 면제 조항을 찾지 못했다. `attributionLogo`를 켜고 NOTICE 문구를 앱 안에 넣는 항목을 설계에 반영해야 한다.
8. **go-talib은 순수 Go라서 cgo 걱정은 없다.** 다만 태그 없이 pseudo-version이고 마지막 갱신이 2026-06이다. 필요한 지표만 테스트와 함께 고정해서 쓰는 것이 낫다.
9. **robfig/cron v3.0.1은 2020년 이후 릴리스가 없다.** 동작은 하지만 유지보수가 멈춘 상태다.
10. **sqlc sqlite 제약.** 위에 정리한 이슈 목록을 기준으로 쿼리 문법을 제한하고, 첫 sqlc 생성을 테스트에 포함해야 한다.
11. **modernc `_pragma`.** 문장 하나씩 반복해서 쓰는 방식이다. WAL을 DSN으로 설정하는 정확한 형태는 첫 실행 테스트로 확인해야 한다.

미확인 항목은 다음과 같다.
- huma Problem Details
- goose embed FS + Up
- lightweight-charts의 panes, series primitives, custom series 지원
- shadcn-svelte의 Tailwind v4 요구 여부
- adapter-static의 옵션 철자
- goose와 decimal의 LICENSE 본문
- Anthropic 구조화 출력이 정식인지 베타인지
