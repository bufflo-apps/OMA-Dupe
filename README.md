# OMA-Dupe

Duplicate file finder for Linux (OneMoreApp). dupeGuru-style core screen:
folders on the left, duplicate groups on the right.


## v2 (2026-12-23) — common progress status

- Scan/hash/trash/move popup: % + done/total + current file + elapsed time. When the total is unknown the bar is animated indeterminate — the old fake 30% is gone.
- Completion, cancellation and failure have distinct titles and stay until you press Close.
- Screen and features unchanged from v1. Bottom `omadupe-v3 · v0.3.0`. Build v2 only.
## Features (v1 core)

- Add folders by path or drag & drop, include-subfolders option
- Find duplicates by same content (size + SHA-256 hash) or same file name
- Group results with copies, size, and wasted space; total space you can free
- The copy to keep is highlighted; auto-select rules: keep oldest / newest /
  shortest path
- Move selected files to the trash (never permanent delete) or to a folder,
  with progress popup and cancel
- Similar-photo finding is planned for a later version (shown disabled)
- 10 themes, English default / Korean saved

Nothing runs automatically: scanning, trashing, and moving only happen when
you press the button.

## Build

```sh
./build-appimage.sh --install-deps --install
```

---

# OMA-Dupe (한국어)

리눅스 중복 파일 찾기 (OneMoreApp). dupeGuru 방식 핵심 화면입니다.

- 폴더 추가(경로 입력·드래그앤드롭), 하위 폴더 포함 옵션
- 같은 내용(크기 + SHA-256 해시) 또는 같은 파일 이름으로 중복 찾기
- 그룹별 결과, 낭비 용량, 절약 가능 총용량 표시
- 남길 복사본 표시, 자동 선택 규칙(오래된 것/새 것/짧은 경로 남기기)
- 선택 파일 휴지통 이동(영구 삭제 없음) 또는 폴더 이동, 진행 팝업·취소
- 비슷한 사진 찾기는 다음 버전 예정
- 테마 10색, 영어 기본/한국어 저장
