# PBai_backEnd

PBai의 Go API 서버다. 프론트는 별도 저장소 [PBai_front](https://github.com/1ncarnati0n/PBai_front)이고, 같은 부모 폴더에 나란히 클론한다.

- 시작 전에 [docs/history.md](docs/history.md)를 읽는다. 지금 상태, 결정한 것과 그 이유, 함정, 다음 할 일이 있다.
- 설계는 [ARCHITECTURE.md](ARCHITECTURE.md)를 본다. Rust 규칙은 옮기지 않기로 했다(2026-12-20, history.md §6 맨 위). [docs/port-inventory.md](docs/port-inventory.md)는 참고용이고, 줄 번호는 태그 `legacy-rust` 기준이다.
- 응답과 문서는 한국어로 쓴다.
- 실주문은 구현하지 않는다. 키와 토큰은 서버 환경 변수에만 둔다. `.env`, `data/`, DB 파일은 커밋하지 않는다.
- 기존 데이터는 지우거나 덮어쓰지 않는다. 커밋과 push는 요청받았을 때만 한다.
- API를 바꾸면 `make generate`를 돌리고 `contracts/openapi.json`을 함께 커밋한다. 프론트에서는 `pnpm sync:api`를 돌린다.
- 끝났다고 말하기 전에 `make verify`를 돌린다.
