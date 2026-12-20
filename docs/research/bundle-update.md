# PBai 번들 · 자동 업데이트 조사 (2026-12-19 기준)

- 목표: GPUI 맥 앱(pbai-app)을 .app/.dmg로 설치하고, GitHub Releases에 새 버전이 올라오면 앱이 감지해 서명 검증 후 교체한다.
- 성공 기준: v0.0.1 → v0.0.2 업데이트가 (1) 변조된 파일은 거부하고 (2) 교체 후 재시작되며 (3) Gatekeeper와 키체인이 다시 막지 않는다.
- 가정 하나: Apple 유료 서명 · 공증 없이 본인 맥(Apple Silicon 추정)에서만 쓴다. 틀리면 결론이 달라지므로 아래에서 "무서명 / 자체서명 / Developer ID" 세 경우로 나눠 적었다.

근거 표기: [공식] Apple 문서·공지·DTS 답변 / [원문] 크레이트·저장소 소스·docs.rs·crates.io API를 직접 연 것 / [사례] 블로그·포럼 / [검색요약] 검색 결과 요약만 본 것 / [미확인].

## 결론

> **2026-12-20 메모:** PBai가 공식 `gpui` 0.3.0으로 옮겨서 `gpui-pre`에 의존하는 `gpui-updater-pre`는 타입이 맞지 않는다. 아래 업데이트 추천은 다시 검토해야 한다.

1. 추천: 번들은 cargo-packager(.app/.dmg) 또는 직접 만든 짧은 스크립트(hdiutil)로 하고, 업데이트는 `gpui-updater-pre`(AprilNEA)에 minisign 검증을 `Signature`/`Strict` 정책으로 켜서 붙인다. 이유: `gpui-pre ^0.3.4` 의존으로 PBai의 0.3.15와 맞고(crates.io 의존성 [원문]), GPUI의 `set_restart_path` 재시작과 GitHub Releases 소스 · minisign · SHA-256을 이미 갖췄다. 약점은 아주 젊고(2026-05 생성, 별 27개) 무서명 동작이 문서에 없다는 점이므로 spike로 확인한 뒤 채택한다.
2. 차선: cargo-packager + cargo-packager-updater. 유지 상태는 더 좋지만(최근 push 2026-12-18) 업데이터에 macOS 재시작과 롤백이 없어 직접 보완해야 한다.
3. 무서명으로 쓸 때 가장 큰 위험은 Gatekeeper가 아니라 키체인이다. ad-hoc 서명은 빌드마다 신원(designated requirement)이 달라져, 업데이트할 때마다 키체인 접근 허용을 다시 물을 가능성이 높다. 자체 서명 인증서를 CI에서 고정해 쓰면 완화될 수 있으나 검증되지 않았다(spike 항목).
4. Velopack과 Sparkle은 이 조건에서 밀린다. Velopack은 문서가 서명 · 공증을 필수로 못 박고 `vpk`에 .NET 8이 필요하다. Sparkle은 ad-hoc 서명이면 로드가 막힐 수 있고 Rust 쪽 사례가 얇다.
5. Zed의 auto_update는 GPL-3.0-or-later이고 자기 서버 전용이라 코드는 재사용하지 못하고, 패턴(hdiutil attach + rsync, bundle-mac 스크립트)만 참고한다.

## 1. 후보 비교표

| 후보 | 번들(.app/.dmg) | 업데이트 | 서명 검증 | GPUI 적용 | 유지 상태 | 라이선스 | 출처 · 확인 여부 |
|---|---|---|---|---|---|---|---|
| (a) cargo-packager (+ updater 0.2.3) | .app, .dmg 둘 다 [원문 README]. 서명 identity가 없으면 서명을 건너뛴다(ad-hoc 폴백 없음) [원문 app/mod.rs] | 확인(엔드포인트 JSON, 204=없음) · 다운로드 · tar.gz 풀어 .app 교체. 재시작 없음, macOS 롤백 없음(백업을 tempdir에 두고 실패 시 복원 안 함), `/Applications` 쓰기 불가면 osascript 관리자 권한 [원문 lib.rs] | minisign(base64 pubkey). 0.2.3 소스에는 `verify_signature`만 있고 main에는 서명된 trusted comment의 version·timestamp 검증이 추가됨(0.2.3 배포판에는 없음) [원문] | 가능(앱 프레임워크 무관, Tauri 불필요). GPUI 재시작은 직접 구현 | packager 0.11.8 (2025-11-27), updater 0.2.3 (2025-07-21). 저장소 push 2026-12-18, 별 525, 이슈 39 [원문 API] | Apache-2.0 / MIT | docs.rs · GitHub · crates 직접 확인. 키 생성 `signer` 서브명령은 미확인. 환경변수 `CARGO_PACKAGER_SIGN_PRIVATE_KEY`(+`_PASSWORD`)는 CLI 소스에서 확인 |
| (b) Velopack | `vpk pack`이 .app, .pkg, 포터블 zip을 만든다. DMG는 직접 [원문 docs] | 확인 · 다운로드 · 교체 · 재시작 시도(문서). `/Applications`이면 AppleScript 권한 상승. 델타 지원 | 업데이트 패키지 검증 방식은 문서에 없음 [미확인]. 서명 · 공증이 "필수"라고 서술. `vpk`에 .NET 8 필요 | Rust crate `velopack` 존재(1.3.39-g8d2844f, 2026-10-17, MIT, 다운로드 약 40만) [원문 crates.io]. Rust 시작 페이지는 있으나 GitHub Releases 소스 설명은 못 찾음 | 활발(2026-10 릴리스 다수) | MIT | 무서명 동작은 문서에 없음 [미확인]. 서명 필수 문구 때문에 이번 가정과 맞지 않을 공산이 큼 |
| (c) cargo-bundle + 직접 업데이터 | cargo-bundle 0.12.0 (2026-09-20), MIT/Apache [원문 crates.io]. dmg 생성 여부는 README를 못 열어 미확인(Zed는 번들 후 hdiutil을 따로 씀) | 직접 구현: GitHub Releases API 조회 → 다운로드 → 검증 → 교체 → 재시작 스크립트 | 마음대로(minisign-verify 또는 ed25519). 구현 책임이 전부 본인 | 가능. 재사용할 부품: `self_update` 1.4.0(2026-12-12, MIT, GitHub 소스, `bundle_path_in_archive`로 .app 통째 교체, `signatures` 기능은 zipsign으로 .zip/.tar.gz 검증) [원문 docs.rs] | self_update 활발 | MIT | 공수 M~L. 아래 gpui-updater가 사실상 이 길을 이미 만든 것 |
| (d) Sparkle 2 | 번들러는 아니다 | 완비된 UI · 확인 · 델타 · 교체 · 재시작 | Ed25519(`SUPublicEDKey`), 개인키는 `generate_keys`가 로그인 키체인에 저장 [원문 공식 문서] | Rust 전용 지원 없음. `sparkle-updater` 0.1.0(hankbao, 단일 버전), Tauri 전용 `tauri-plugin-sparkle-updater` 0.2.2 [검색요약]. `gpui-updater`가 "Sparkle 2 driver"를 제공한다고 README에 있음 [원문 README, 미시험] | Sparkle 2.11.0 (2026-12-13) [원문 API] | MIT(+번들 일부 BSD · zlib) | ad-hoc 서명이면 library validation 때문에 프레임워크 로드가 막힐 수 있다고 공식 문서가 경고. Developer ID 서명이 안전. 이번 가정에서는 부적합 |
| (e) Zed `auto_update` | 번들은 `script/bundle-mac`: cargo-bundle(Zed 포크 0.6.1-zed) → codesign → notarytool → hdiutil DMG [원문] | 시간당 폴링 → `/releases/{channel}/latest/asset` → 임시폴더에 다운로드 → `hdiutil attach` → `rsync -av --delete`로 .app 덮어쓰기 → `set_restart_path` [원문] | `auto_update.rs` 안에는 서명 · 체크섬 검증이 보이지 않음(검증은 이 파일 밖에서 하는지는 미확인). Zed 릴리스에는 .sig 없이 GitHub의 sha256 digest만 있음 [원문 API] | GPUI의 본가라 구조가 같다. 그러나 전용 서버(zed.dev) 전제 | 매우 활발(v1.33.0, 2026-12-16) | crate가 GPL-3.0-or-later [원문 Cargo.toml]. 코드 복사 불가. GPUI 자체(Apache-2.0)와 다름 | 패턴 참고용. 재사용할 수 있는 것은 방법(hdiutil + rsync + 재시작 경로)뿐 |
| (f1) gpui-updater-pre 0.4.4 (AprilNEA) | 번들러 아님. 입력은 .dmg(macOS) [원문] | GitHub Releases / 정적 JSON / Sparkle appcast 소스. 확인 · 재개 가능 다운로드 · 마운트 후 `ditto`로 복사 → 교체. 재시작은 `App::set_restart_path` + `cx.restart()`. 실행 위치가 App Translocation · 읽기 전용 · 쓰기 불가이면 다운로드 전에 거부. 롤백은 문서에서 못 찾음 [원문 docs.rs] | SHA-256 · minisign · Sparkle Ed25519 · 만료되는 서명 매니페스트 · 키 교체. 기본 정책은 `BestEffort`로 서명이 없으면 그냥 설치한다. 닫힌 검증을 하려면 `Signature` 또는 `Strict`가 필수 [원문 verify 문서]. macOS 코드서명 Team ID 검사는 설치된 앱이 팀 서명일 때만 작동, `CodeSigning::Off`로 끌 수 있음 | `gpui-pre ^0.3.4` 의존이라 PBai 0.3.15와 호환 [원문 crates.io 의존성]. GPUI 엔티티로 상태를 노출 | 2026-05-30 생성, 0.4.4 (2026-10-23), 별 27, 이슈 0, 다운로드(pre) 약 2.4만 [원문 API]. 사실상 1인 프로젝트로 보임 | Apache-2.0 또는 MIT | 설치 문서가 "이미 공증된 .app"을 전제. ad-hoc 앱에서의 동작은 문서에 없음 [미확인] |
| (f2) 그 밖의 GPUI 앱 | herdr-gpui는 공증된 DMG를 배포 [검색요약], Cap은 GPUI 쓰는 업데이트 파이프라인 글 [검색요약, 어떤 업데이터인지 미확인], kael 0.2.0 `auto_updater.rs`(Sparkle 호환 경로) [검색요약, 성숙도 미확인] | - | - | - | - | - | 전부 원문을 직접 열지 못함 [미확인]. Zed 외의 널리 쓰이는 표준은 못 찾았다 |

참고: cargo-packager의 이슈 39건, gpui-updater-pre 이슈 0건은 개수만 본 것이고 내용은 읽지 않았다.

## 2. 서명 없는 맥에서의 동작

### 근거 요약

| 항목 | 내용 | 근거 세기 |
|---|---|---|
| 격리(quarantine) 부여 주체 | 브라우저(Safari 등)가 받은 파일에 `com.apple.quarantine`을 붙이고, 격리된 앱을 실행하면 Gatekeeper가 작동한다. Finder의 압축 해제는 격리를 전파하지만 `tar`/`unzip`은 전파하지 않는다. `curl`, `scp`는 격리하지 않는다. 이 속성은 API로 문서화되지 않았고 `quarantinePropertiesKey`를 쓰라고 한다 | [공식] Apple DTS, developer.apple.com/forums/thread/706442 |
| 앱이 직접 받은 파일(reqwest 등) | 격리가 없을 것으로 예상된다. 비샌드박스 앱의 URLSession으로 받은 업데이트에 격리가 없어 경고 없이 열렸다는 보고가 있다. reqwest 자체는 직접 확인 못 함 | [사례] flaviocopes.com/mac-app-updates. reqwest는 [미확인]. spike에서 `xattr -l`로 확인 |
| 첫 실행 우회 | Sequoia부터 Control-클릭으로 우회할 수 없다. 한 번 실행을 시도해 막힌 뒤 시스템 설정 > 개인정보 보호 및 보안 > "그래도 열기"(Open Anyway)로 허용한다. 관리자 암호가 필요할 수 있다 | [공식] developer.apple.com/news/?id=saqachfa(Control-클릭 폐지) + Apple 지원 안내(검색 결과로 확인, 원문 페이지는 직접 안 엶) |
| 격리 속성 제거(`xattr -dr com.apple.quarantine`) | 자주 쓰이는 방법이지만 Apple이 권하는 공식 절차는 아니다 | [사례] |
| 업데이트로 교체된 .app이 다시 막히나 | 앱이 직접 받아 교체하면 격리가 붙지 않으므로 다시 막히지 않을 가능성이 높다. 반대로 사용자가 브라우저로 새 DMG를 받아 설치하면 매번 격리 → "그래도 열기" 절차를 반복한다 | [사례] + 추론. 시험 필요 |
| Apple Silicon에서 ad-hoc 서명 필요 여부 | arm64 코드는 서명되어야 하고 ad-hoc이면 충분하며 링커가 자동으로 붙인다는 개발자 설명이 있다. Apple 문서로는 확인 못 함. 번들 안의 리소스를 건드렸다면 `codesign --force --deep -s -`로 다시 봉인하는 것이 안전하다고 보지만 이것도 시험 대상 | [사례] / [미확인] |
| App Translocation | 격리된 상태로 DMG나 다운로드 폴더에서 바로 실행하면 읽기 전용 임시 경로에서 실행되어 자기 교체가 실패한다. gpui-updater는 이 경로를 업데이트 전에 거부한다 | [원문] gpui-updater docs. 첫 설치는 /Applications(또는 ~/Applications)로 복사 후 실행하도록 안내 |
| 키체인 재확인 | 파일 기반 키체인은 앱의 designated requirement(DR)로 접근 제어를 한다. ad-hoc 서명 코드는 안정된 DR이 없어 macOS가 N+1 버전을 같은 코드로 알아보지 못한다. Apple DTS는 안정된 서명 신원을 권한다(개발 중 Apple Development, 직접 배포 Developer ID). 이 답변은 화면 녹화 권한 스레드에서 나온 것이어서 키체인에 대한 일반 원칙의 직접 증거는 아니다 | [공식] DTS, developer.apple.com/forums/thread/795739. 파일 기반 키체인이 DR로 접근 제어한다는 말은 DTS 스레드 732869. 키체인에 대한 ad-hoc 직접 실험은 [미확인] |
| 데이터 보호 키체인 | DTS는 데이터 보호 키체인으로 옮기라고 권한다(TestFlight 문제 스레드). 다만 이것은 보통 entitlement와 프로비저닝 프로파일이 필요해 무서명 앱에 적용되는지는 확인 못 함 | [공식] 732869 / 적용 가능성 [미확인] |

### 세 경우

- 경우 A. 완전 무서명 또는 빌드마다 ad-hoc: Gatekeeper는 첫 설치(브라우저 다운로드)에서만 "그래도 열기" 한 번. 업데이트를 앱이 직접 받으면 격리 없음(시험 필요). 키체인은 업데이트마다 허용을 다시 묻을 가능성이 높다. 이 경우 API 키를 키체인에 두는 PBai의 설계가 가장 불편해진다.
- 경우 B. 자체 서명 인증서를 한 번 만들어 .p12를 CI secret에 보관하고 항상 같은 신원으로 서명: Gatekeeper는 A와 같다(공증이 아니므로 첫 설치 우회 필요). 키체인은 DR이 `identifier + certificate leaf`로 고정되어 재확인이 없을 가능성이 있다. 이것은 추론이며 검증이 필요하다. DTS의 "ideally one issued by Apple" 문구 때문에 Apple 인증서가 아닌 경우의 동작은 확실하지 않다. 비용 0원이므로 spike에서 가장 먼저 시험할 가치가 있다.
- 경우 C. Developer ID + 공증(유료 연 99달러): 브라우저로 받아도 Gatekeeper가 경고 없이 열고, DR이 안정되어 키체인 · 권한 재확인이 없으며 Sparkle · Velopack을 포함해 모든 후보가 문서대로 동작한다. Zed의 bundle-mac은 서명 secret이 있을 때만 notarytool + stapler를 실행하고 없으면 ad-hoc으로 폴백한다 [원문]. 다만 이 비용을 낼지는 사용자 결정.

## 3. 릴리스 흐름 최소 예 (설계 스케치, 실행하지 않았음)

확인한 것: `CARGO_PACKAGER_SIGN_PRIVATE_KEY`, `cargo packager --release`, Zed bundle-mac의 단계. 확인 못 한 것: minisign 정확한 플래그, cargo-packager `signer` 서브명령, `macos.signing-identity = "-"` 지원 여부. 따라서 아래 명령은 구조를 보이는 초안이다.

```yaml
name: release
on:
  push:
    tags: ['v*']
permissions:
  contents: write        # Release 업로드용
jobs:
  mac:
    runs-on: macos-latest        # Apple Silicon 러너(arm64)
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable   # PBai는 rust-toolchain 고정(1.100.1)을 따른다
      - run: cargo build --release -p pbai-app --target aarch64-apple-darwin
      # 번들: cargo-packager(.app/.dmg) 또는 직접 만든 Info.plist + hdiutil create
      - run: cargo install cargo-packager --locked && cargo packager --release
      # 서명(경우 A/B): ad-hoc 또는 고정 자체서명 인증서
      #   경우 B: .p12를 secrets에서 임시 키체인에 import 후 codesign -s "<이름>" --force --deep PBai.app
      #   경우 A: codesign -s - --force --deep PBai.app
      # 업데이트 서명(minisign): 비밀키는 secrets.MINISIGN_KEY, 암호는 secrets.MINISIGN_PASSWORD
      - run: minisign -S -s <(echo "$MINISIGN_KEY") -t "version:${GITHUB_REF_NAME#v}" -m PBai.dmg   # 플래그 [미확인]
        env:
          MINISIGN_KEY: ${{ secrets.MINISIGN_KEY }}
      - run: shasum -a 256 PBai.dmg > SHA256SUMS
      - env:
          GH_TOKEN: ${{ github.token }}
        run: gh release upload "$GITHUB_REF_NAME" PBai.dmg PBai.dmg.minisig SHA256SUMS --clobber
```

- 공개키는 앱 소스에 박고(소스에 넣어도 무방), 비밀키와 암호만 GitHub secrets에 둔다. 키를 분실하면 기존 설치본은 새 키를 못 믿으므로 키 교체 경로(gpui-updater는 key rotation 지원)를 처음부터 정해 둔다.
- 서명에 버전 묶기(`version:` trusted comment)를 쓰면 옛 릴리스로 되돌리는 공격을 막을 수 있다. cargo-packager-updater의 main과 gpui-updater(`VersionBinding::Required`)가 이 방식 [원문].
- API 키는 어떤 단계에도 넣지 않는다.

## 4. 추천과 spike 계획

### 추천 근거(기준 순서)
1. 서명 검증이 실패 시 닫히는가: gpui-updater-pre는 `Signature`/`Strict`로 가능. cargo-packager-updater는 항상 검증. 직접 구현은 본인 책임.
2. 무서명/ad-hoc에서 동작하는가: 셋 다 문서로는 확정 못 함. spike 대상.
3. gpui-pre 0.3.15와 맞는가: gpui-updater-pre만 GPUI 연동(재시작, 엔티티)을 제공하고 호환 범위도 맞다.
4. 유지 상태: cargo-packager가 더 안정적이고 gpui-updater는 젊다. 채택 후에도 소스가 작아 포크하기 쉽다는 점이 보완책.

### Spike (반나절~하루, 코드는 사용자가 승인 후 별도 작업)
만들 것: 아무 일도 안 하는 최소 GPUI 창에 버전 문자열과 "업데이트 확인" 버튼만 있는 앱 + 키체인에 더미 항목 읽기. 버전 0.0.1과 0.0.2를 태그로 비공개/테스트 저장소 Release에 올린다.

| 시험 | 합격 조건 |
|---|---|
| 1. 변조 | DMG 한 바이트를 바꿔 올린 릴리스를 `Signature` 정책에서 거부 |
| 2. 서명 누락 | .minisig를 지운 릴리스도 거부(BestEffort로 통과하지 않게 정책 확인) |
| 3. 교체 · 재시작 | 0.0.1 → 0.0.2로 /Applications(또는 ~/Applications)에서 자동 교체되고 새 버전으로 다시 뜬다. 관리자 암호 프롬프트가 뜨는지 기록 |
| 4. Gatekeeper | 브라우저로 받은 DMG는 첫 실행에서 "그래도 열기"로 통과. 앱이 받은 업데이트는 `xattr -l`에 격리가 없고 재실행이 막히지 않음 |
| 5. 키체인(핵심) | 0.0.1에서 "항상 허용" 후 0.0.2로 업데이트했을 때 프롬프트 횟수를 경우 A(ad-hoc)와 경우 B(고정 자체서명)로 각각 기록. B에서 0회면 B 채택, A와 B 모두 매번 뜨면 키체인 대신 다른 저장 방식이나 Developer ID를 검토 |
| 6. DR 확인 | `codesign -d -r- PBai.app` 결과가 A는 `cdhash`, B는 identifier + certificate 형태인지 기록 |

채택 기준: 1~4 합격 + 5에서 B(또는 C)가 재확인 0회. 4에서 gpui-updater가 ad-hoc 앱 설치를 거부하면 차선(cargo-packager-updater + 직접 재시작 스크립트)으로 같은 시험을 반복한다.

## 5. 미확인 목록

- cargo-packager `signer generate/sign` 서브명령과 키 생성 방법, `macos.signing-identity = "-"`(ad-hoc) 지원, 업데이트용 tar.gz 생성 단계(app/mod.rs는 만들지 않음, 다른 모듈이 담당할 것으로 추정).
- 현재 배포판 cargo-packager-updater 0.2.3에 서명된 메타데이터(version/timestamp) 검증이 없음(main에는 있으나 미배포로 보임).
- cargo-bundle README(404) — .dmg 생성 여부.
- Velopack: 업데이트 패키지 검증 방식, 무서명/ad-hoc 동작, GitHub Releases 소스 문서.
- gpui-updater: ad-hoc 앱 설치 · 업데이트 동작, 롤백, macOS 재시작 세부, 유지보수 이력 상세. Sparkle driver의 실제 동작.
- reqwest로 받은 파일에 격리가 붙는지(URLSession 사례만 확인). Info.plist `LSFileQuarantineEnabled`의 영향.
- 자체 서명 인증서(경우 B)가 키체인 DR을 안정시키는지, 데이터 보호 키체인이 무서명 앱에서 쓰이는지.
- Apple Silicon에서 ad-hoc 서명 필수 · 링커 자동 서명을 Apple 문서(예: Big Sur 릴리스 노트)로 확인하지 못함. TN3127 본문은 열리지 않았음.
- 검색요약만 본 것: hankbao/sparkle-updater, tauri-plugin-sparkle-updater, kael, release-hub, herdr-gpui, Cap, Homebrew 사례.
- macOS 러너 종류(Apple Silicon 여부), Intel 맥 지원 필요 여부는 사용자 환경 확인 필요.

## 출처

- https://github.com/crabnebula-dev/cargo-packager , https://api.github.com/repos/crabnebula-dev/cargo-packager/releases , https://raw.githubusercontent.com/crabnebula-dev/cargo-packager/main/crates/updater/src/lib.rs , https://docs.rs/crate/cargo-packager-updater/0.2.3/source/src/lib.rs , https://raw.githubusercontent.com/crabnebula-dev/cargo-packager/main/crates/packager/src/package/app/mod.rs , https://raw.githubusercontent.com/crabnebula-dev/cargo-packager/main/crates/packager/src/cli/mod.rs
- https://docs.velopack.io/packaging/operating-systems/macos , https://docs.velopack.io/packaging/signing , https://docs.velopack.io/getting-started/rust , https://crates.io/api/v1/crates/velopack
- https://sparkle-project.org/documentation/ , https://api.github.com/repos/sparkle-project/Sparkle/releases
- https://raw.githubusercontent.com/zed-industries/zed/main/crates/auto_update/src/auto_update.rs , https://raw.githubusercontent.com/zed-industries/zed/main/script/bundle-mac , https://raw.githubusercontent.com/zed-industries/zed/main/crates/auto_update/Cargo.toml
- https://github.com/AprilNEA/gpui-updater , https://crates.io/api/v1/crates/gpui-updater-pre , https://docs.rs/gpui-updater-core/latest/gpui_updater_core/verify/index.html , https://docs.rs/gpui-updater-core/latest/gpui_updater_core/install/index.html
- https://docs.rs/self_update/latest/self_update/ , https://crates.io/api/v1/crates/cargo-bundle
- https://developer.apple.com/forums/thread/706442 , https://developer.apple.com/forums/thread/795739 , https://developer.apple.com/forums/thread/732869 , https://developer.apple.com/news/?id=saqachfa , https://flaviocopes.com/mac-app-updates/
