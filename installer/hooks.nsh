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

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro StopHost
  ; From the app's own build folder, so the two always come from the same build.
  File "/oname=$INSTDIR\sarout-host.exe" "${MAINBINARYSRCPATH}\..\sarout-host.exe"
  WriteRegStr HKCU "Software\Google\Chrome\${HOST_KEY}" "" "$INSTDIR\com.sarout.host.chrome.json"
  WriteRegStr HKCU "Software\Mozilla\${HOST_KEY}" "" "$INSTDIR\com.sarout.host.firefox.json"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  DeleteRegKey HKCU "Software\Google\Chrome\${HOST_KEY}"
  DeleteRegKey HKCU "Software\Mozilla\${HOST_KEY}"
  !insertmacro StopHost
  Delete "$INSTDIR\sarout-host.exe"
!macroend
