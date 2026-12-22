; Ships the native messaging host and tells Chrome and Firefox where it is (docs/PROTOCOL.md).

!define HOST_KEY "NativeMessagingHosts\com.sarout.host"

; A browser keeps the host running, and Windows won't replace or delete a running exe. Killed, not
; asked: the restart manager waits 30 s for a program without a window, and the host has no state.
!macro StopHost
  nsis_tauri_utils::KillProcessCurrentUser "sarout-host.exe"
  Pop $R0
  ${If} $R0 = 0
    ; Its file stays locked for a moment.
    Sleep 500
  ${EndIf}
!macroend

; Leaves alone a key that points at another install or a debug build.
!macro RemoveKeyIfOurs parent manifest
  ReadRegStr $R0 HKCU "${parent}\${HOST_KEY}" ""
  ${If} $R0 == "$INSTDIR\${manifest}"
    DeleteRegKey HKCU "${parent}\${HOST_KEY}"
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Without the keys, a browser that lost its host can't start the old one again before the copy.
  DeleteRegKey HKCU "Software\Google\Chrome\${HOST_KEY}"
  DeleteRegKey HKCU "Software\Mozilla\${HOST_KEY}"
  !insertmacro StopHost
  ; From the app's own build folder, so the two always come from the same build.
  File "/oname=$INSTDIR\sarout-host.exe" "${MAINBINARYSRCPATH}\..\sarout-host.exe"
  WriteRegStr HKCU "Software\Google\Chrome\${HOST_KEY}" "" "$INSTDIR\com.sarout.host.chrome.json"
  WriteRegStr HKCU "Software\Mozilla\${HOST_KEY}" "" "$INSTDIR\com.sarout.host.firefox.json"
!macroend

; Not PREUNINSTALL: that runs before the "Sarout is running" prompt, where the user can still cancel.
!macro NSIS_HOOK_POSTUNINSTALL
  !insertmacro RemoveKeyIfOurs "Software\Google\Chrome" "com.sarout.host.chrome.json"
  !insertmacro RemoveKeyIfOurs "Software\Mozilla" "com.sarout.host.firefox.json"
  !insertmacro StopHost
  Delete "$INSTDIR\sarout-host.exe"
  ; Tauri's own attempt failed while the host was still in there.
  RMDir "$INSTDIR"
!macroend
