; Papote's additions to Tauri's NSIS installer (bundle.windows.nsis.installerHooks).
;
; papote-server is installed beside papote-app, where the app looks for it
; (src/sidecar.rs, server_beside), and papote-plugin-runner beside the server, where the server
; looks for it to start wasm plugins (papote-server/src/main.rs, papote-plugin-host's
; sandbox.rs). rtk goes there too, with its licence: the server runs it from beside the runner,
; never from PATH, and checks its version at start (papote-server/src/rtk.rs). vcruntime140.dll is
; Microsoft's Visual C++ runtime, which rtk.exe needs and a fresh Windows lacks; Papote's own programs
; link it statically (tools/release-common/vcruntime.mjs). THIRD-PARTY-NOTICES.txt,
; the licences of the crates, npm packages and vendored files the app carries, goes beside
; papote-app.exe; tools/notices/build.mjs writes it into the same release folder. None is a Tauri
; externalBin: tauri-build would then copy them into <target>/<profile>/ on every build, debug
; ones included, over the binaries cargo builds there.
; The installer takes them from cargo's release folder, papote-target/release beside the
; repository (build.target-dir in .cargo/config.toml): the servers built by beforeBuildCommand's
; cargo build, rtk put there by its `node tools/rtk/fetch.mjs release` (the version and the
; archive's SHA-256 pinned in tools/rtk/pin.json). Another target folder (CARGO_TARGET_DIR) is
; not supported here: tools/release-common/tauri-build.mjs refuses to build when cargo's target
; folder is not that one.
;
; The paths are fixed when this file is included, relative to this file:
; <repo>/crates/papote-app/windows -> <repo>/../papote-target/release.
!define PAPOTE_SERVER_EXE "${__FILEDIR__}\..\..\..\..\papote-target\release\papote-server.exe"
!define PAPOTE_RUNNER_EXE "${__FILEDIR__}\..\..\..\..\papote-target\release\papote-plugin-runner.exe"
!define PAPOTE_RTK_EXE "${__FILEDIR__}\..\..\..\..\papote-target\release\rtk.exe"
!define PAPOTE_VCRUNTIME "${__FILEDIR__}\..\..\..\..\papote-target\release\vcruntime140.dll"
!define PAPOTE_RTK_LICENSE "${__FILEDIR__}\..\..\..\..\papote-target\release\rtk-LICENSE.txt"
!define PAPOTE_NOTICES "${__FILEDIR__}\..\..\..\..\papote-target\release\THIRD-PARTY-NOTICES.txt"

!macro NSIS_HOOK_POSTINSTALL
  SetOutPath "$INSTDIR"
  File "/oname=papote-server.exe" "${PAPOTE_SERVER_EXE}"
  File "/oname=papote-plugin-runner.exe" "${PAPOTE_RUNNER_EXE}"
  File "/oname=rtk.exe" "${PAPOTE_RTK_EXE}"
  File "/oname=vcruntime140.dll" "${PAPOTE_VCRUNTIME}"
  File "/oname=rtk-LICENSE.txt" "${PAPOTE_RTK_LICENSE}"
  File "/oname=THIRD-PARTY-NOTICES.txt" "${PAPOTE_NOTICES}"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  Delete "$INSTDIR\papote-server.exe"
  Delete "$INSTDIR\papote-plugin-runner.exe"
  Delete "$INSTDIR\rtk.exe"
  Delete "$INSTDIR\vcruntime140.dll"
  Delete "$INSTDIR\rtk-LICENSE.txt"
  Delete "$INSTDIR\THIRD-PARTY-NOTICES.txt"
!macroend
