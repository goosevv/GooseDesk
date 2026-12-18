# -*- coding: utf-8 -*-
; GooseDesk per-user installer. The data directory is never a target.
Unicode true
!include MUI2.nsh
!include LogicLib.nsh
!include FileFunc.nsh
!include x64.nsh
!include WinVer.nsh

!ifndef APP_VERSION
  !error "Set APP_VERSION to X.Y.Z (see build.sh)."
!endif
!ifndef STAGE_DIR
  !error "Set STAGE_DIR to the prepared portable GooseDesk folder."
!endif
!ifndef OUTPUT_EXE
  !error "Set OUTPUT_EXE to the destination setup executable."
!endif
!ifdef NATIVE_APP
  !define ACTIVE_EXE "GooseDesk.exe"
!else
  !define ACTIVE_EXE "goosedesk-server.exe"
!endif
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\GooseDesk"
!define WEBVIEW2_KEY "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
!define WEBVIEW2_URL "https://developer.microsoft.com/microsoft-edge/webview2/"

Var Existing
Var SafeRoot
Var SafePayload
Var Budget
!ifdef NATIVE_APP
  Var QuietUpdate
  Var WaitPid
  Var MatchParent
  Var Receipt
  Var Stage
  Var CanRelaunch
!endif

Name "GooseDesk"
OutFile "${OUTPUT_EXE}"
InstallDir "$LOCALAPPDATA\Programs\GooseDesk"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ShowInstDetails show
ShowUninstDetails show

VIProductVersion "${APP_VERSION}.0"
VIFileVersion "${APP_VERSION}.0"
VIAddVersionKey /LANG=1033 "ProductName" "GooseDesk"
VIAddVersionKey /LANG=1033 "FileDescription" "GooseDesk Setup"
VIAddVersionKey /LANG=1033 "ProductVersion" "${APP_VERSION}"
VIAddVersionKey /LANG=1033 "FileVersion" "${APP_VERSION}"
VIAddVersionKey /LANG=1033 "CompanyName" "GooseDesk"
VIAddVersionKey /LANG=1033 "LegalCopyright" "GooseDesk"
!ifdef NATIVE_APP
  ; Part of the signed artifact, not a new field in the versioned JSON manifest.
  VIAddVersionKey /LANG=1033 "GooseDeskUpdateProtocol" "1"
!endif

!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "$(WelcomeTitle)"
!define MUI_WELCOMEPAGE_TEXT "$(WelcomeText)"
!insertmacro MUI_PAGE_WELCOME
!define MUI_PAGE_CUSTOMFUNCTION_PRE DirectoryPre
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE CheckDestination
!define MUI_DIRECTORYPAGE_TEXT_TOP "$(ChooseDestination)"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_NOTCHECKED
!define MUI_FINISHPAGE_RUN_TEXT "$(RunText)"
!define MUI_FINISHPAGE_RUN_FUNCTION LaunchGooseDesk
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Russian"
!insertmacro MUI_LANGUAGE "Ukrainian"

LangString WelcomeTitle ${LANG_ENGLISH} "GooseDesk Setup"
LangString WelcomeTitle ${LANG_RUSSIAN} "Установка GooseDesk"
LangString WelcomeTitle ${LANG_UKRAINIAN} "Встановлення GooseDesk"
LangString WelcomeText ${LANG_ENGLISH} "This wizard installs GooseDesk for your Windows account. No administrator access or sign-in is required.$\r$\n$\r$\nUpdating? Exit GooseDesk first. For the old browser version, close its server window too. Your projects are kept."
LangString WelcomeText ${LANG_RUSSIAN} "GooseDesk устанавливается только для вашего пользователя Windows. Права администратора и вход не нужны.$\r$\n$\r$\nПеред обновлением закройте GooseDesk. В старой версии с браузером закройте также окно сервера. Ваши проекты сохранятся."
LangString WelcomeText ${LANG_UKRAINIAN} "GooseDesk встановлюється лише для вашого користувача Windows. Права адміністратора та вхід не потрібні.$\r$\n$\r$\nПеред оновленням закрийте GooseDesk. У старій версії з браузером закрийте також вікно сервера. Ваші проєкти буде збережено."
LangString RunText ${LANG_ENGLISH} "Open GooseDesk"
LangString RunText ${LANG_RUSSIAN} "Открыть GooseDesk"
LangString RunText ${LANG_UKRAINIAN} "Відкрити GooseDesk"
LangString Unsupported ${LANG_ENGLISH} "GooseDesk requires 64-bit Windows 10 or newer."
LangString Unsupported ${LANG_RUSSIAN} "Для GooseDesk нужна 64-битная Windows 10 или новее."
LangString Unsupported ${LANG_UKRAINIAN} "Для GooseDesk потрібна 64-розрядна Windows 10 або новіша."
LangString MissingRuntime ${LANG_ENGLISH} "GooseDesk requires the Microsoft Edge WebView2 Runtime. Install it from ${WEBVIEW2_URL} and run setup again. The existing GooseDesk installation has not been changed."
LangString MissingRuntime ${LANG_RUSSIAN} "Для GooseDesk нужна среда Microsoft Edge WebView2 Runtime. Установите её с ${WEBVIEW2_URL}, затем снова запустите установщик. Предыдущая версия GooseDesk не изменена."
LangString MissingRuntime ${LANG_UKRAINIAN} "Для GooseDesk потрібне середовище Microsoft Edge WebView2 Runtime. Встановіть його з ${WEBVIEW2_URL}, потім знову запустіть інсталятор. Попередню версію GooseDesk не змінено."

LangString AlreadyRunning ${LANG_ENGLISH} "Another GooseDesk setup is already open. Finish it first."
LangString AlreadyRunning ${LANG_RUSSIAN} "Установщик GooseDesk уже открыт. Сначала закройте его."
LangString AlreadyRunning ${LANG_UKRAINIAN} "Інсталятор GooseDesk вже відкрито. Спочатку закрийте його."
LangString UpdateWait ${LANG_ENGLISH} "GooseDesk is still open. Close it, then run this installer again."
LangString UpdateWait ${LANG_RUSSIAN} "GooseDesk ещё открыт. Закройте его и снова запустите установщик."
LangString UpdateWait ${LANG_UKRAINIAN} "GooseDesk ще відкрито. Закрийте його й повторно запустіть інсталятор."
LangString CloseServer ${LANG_ENGLISH} "Exit GooseDesk and close any old server window, then try again. The current app and projects have not been overwritten."
LangString CloseServer ${LANG_RUSSIAN} "Закройте GooseDesk и окно сервера старой версии, затем попробуйте снова. Текущая программа и проекты не перезаписаны."
LangString CloseServer ${LANG_UKRAINIAN} "Закрийте GooseDesk та вікно сервера попередньої версії, потім спробуйте ще раз. Поточну програму та проєкти не перезаписано."
LangString Failed ${LANG_ENGLISH} "GooseDesk Setup could not finish. Your project database was not touched. Check disk space and close the GooseDesk server before retrying."
LangString Failed ${LANG_RUSSIAN} "Не удалось завершить установку GooseDesk. База проектов не изменена. Проверьте свободное место и закройте окно сервера перед повтором."
LangString Failed ${LANG_UKRAINIAN} "Не вдалося завершити встановлення GooseDesk. Базу проєктів не змінено. Перевірте вільне місце та закрийте вікно сервера перед повтором."

LangString ChooseDestination ${LANG_ENGLISH} "Choose a new or empty GooseDesk folder on a local drive. Updates will keep this location."
LangString ChooseDestination ${LANG_RUSSIAN} "Выберите новую или пустую папку GooseDesk на локальном диске. Обновления сохранят этот путь."
LangString ChooseDestination ${LANG_UKRAINIAN} "Виберіть нову або порожню папку GooseDesk на локальному диску. Оновлення збережуть цей шлях."
LangString BadDestination ${LANG_ENGLISH} "Use a new or empty folder named GooseDesk on a local drive. The destination cannot be inside Windows, Program Files, or a linked folder. If updating, verify the existing installation."
LangString BadDestination ${LANG_RUSSIAN} "Укажите новую или пустую папку GooseDesk на локальном диске. Нельзя выбрать Windows, Program Files или папку-ссылку. Если это обновление, проверьте существующую установку."
LangString BadDestination ${LANG_UKRAINIAN} "Укажіть нову або порожню папку GooseDesk на локальному диску. Не можна вибрати Windows, Program Files або папку-посилання. Якщо це оновлення, перевірте наявну інсталяцію."

!macro InitCommon
  SetShellVarContext current
  SetRegView 64
  System::Call 'kernel32::CreateMutexW(p 0, i 0, w "Local\GooseDeskSetupLock") p .r0 ?e'
  Pop $1
  ${If} $0 = 0
  ${OrIf} $1 = 183
    MessageBox MB_ICONEXCLAMATION|MB_OK "$(AlreadyRunning)" /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
!macroend

!macro CheckAppCanBeMoved AppDir Executable FailureLabel
  ${If} ${FileExists} "${AppDir}\${Executable}"
    ; A running or locked executable cannot be opened for exclusive write.
    System::Call 'kernel32::CreateFileW(w "${AppDir}\${Executable}", i 0xC0000000, i 0, p 0, i 3, i 0x80, p 0) p .r0'
    ${If} $0 = -1
      !if "${FailureLabel}" != ""
        !ifdef NATIVE_APP
          ${If} $QuietUpdate = 1
            Goto ${FailureLabel}
          ${EndIf}
        !endif
      !endif
      MessageBox MB_ICONEXCLAMATION|MB_OK "$(CloseServer)" /SD IDOK
      SetErrorLevel 1
      Abort
    ${EndIf}
    System::Call 'kernel32::CloseHandle(p r0)'
  ${EndIf}
!macroend

!macro CheckInstalledApp Directory FailureLabel
  !insertmacro CheckAppCanBeMoved "${Directory}" "GooseDesk.exe" "${FailureLabel}"
  !insertmacro CheckAppCanBeMoved "${Directory}" "goosedesk-server.exe" "${FailureLabel}"
!macroend

!ifdef NATIVE_APP
Function RequireWebView2
  ; Microsoft documents the 32-bit registry view for per-machine x64
  ; Windows installations, and the standard key for per-user installations.
  SetRegView 32
  ReadRegStr $2 HKLM "${WEBVIEW2_KEY}" "pv"
  SetRegView 64
  ${If} $2 == ""
  ${OrIf} $2 == "0.0.0.0"
    ReadRegStr $2 HKCU "${WEBVIEW2_KEY}" "pv"
  ${EndIf}
  ${If} $2 == ""
  ${OrIf} $2 == "0.0.0.0"
    StrCpy $Stage "failed"
    Call WriteReceipt
    MessageBox MB_ICONEXCLAMATION|MB_OK "$(MissingRuntime)" /SD IDOK
    SetErrorLevel 2
    Abort
  ${EndIf}
FunctionEnd
!endif

!macro CheckPayloads Prefix
  StrCpy $Budget 2048
  StrCpy $SafePayload 1
  Push "$INSTDIR\app"
  Call ${Prefix}ScanPayload
  Push "$INSTDIR\app.old"
  Call ${Prefix}ScanPayload
  Push "$INSTDIR\app.new"
  Call ${Prefix}ScanPayload
!macroend

!macro SafeRegularFile Path MustExist ErrorLabel
  System::Call 'kernel32::GetFileAttributesW(w "${Path}") i .r8 ?e'
  Pop $9
  ${If} $8 = -1
    !if "${MustExist}" == "yes"
      Goto ${ErrorLabel}
    !else
      ${If} $9 != 2
      ${AndIf} $9 != 3
        Goto ${ErrorLabel}
      ${EndIf}
    !endif
  ${Else}
    IntOp $9 $8 & 0x410
    ${If} $9 != 0
      Goto ${ErrorLabel}
    ${EndIf}
  ${EndIf}
!macroend

; Compare only the actual running native process image to the registered install.
; The old client's PID can opt in only if the process is still inspectable.
!ifdef NATIVE_APP
Function InstalledParent
  StrCpy $MatchParent 0
  StrCmp $Existing 1 0 parent_done
  StrCmp $WaitPid "" parent_done
  System::Call 'kernel32::OpenProcess(i 0x1000, i 0, i $WaitPid) p .r6'
  StrCmp $6 0 parent_done
  StrCpy $9 ${NSIS_MAX_STRLEN}
  System::Call 'kernel32::QueryFullProcessImageNameW(p r6, i 0, w .r8, *i r9) i .r7'
  System::Call 'kernel32::CloseHandle(p r6)'
  StrCmp $7 0 parent_done
  StrCmp $8 "$INSTDIR\app\GooseDesk.exe" 0 parent_done
  StrCpy $MatchParent 1
  parent_done:
FunctionEnd

Function ParseHandoff
  ${GetParameters} $3
  ClearErrors
  ${GetOptions} $3 "/GOOSEDESK_WAIT_PID=" $WaitPid
  IfErrors skip_handoff
  IntFmt $5 "%u" $WaitPid
  StrCmp $WaitPid $5 0 invalid_handoff
  StrCmp $5 0 invalid_handoff
  Call InstalledParent
  ClearErrors
  ${GetOptions} $3 "/GOOSEDESK_INAPP=" $4
  IfErrors legacy_handoff
  StrCmp $4 "1" 0 invalid_handoff
  ClearErrors
  ${GetOptions} $3 "/GOOSEDESK_RECEIPT=" $Receipt
  IfErrors invalid_handoff
  StrLen $5 $Receipt
  StrCmp $5 36 0 invalid_handoff
  StrCmp $MatchParent 1 0 invalid_handoff
  Goto enable_quiet
  legacy_handoff:
  StrCmp $MatchParent 1 0 skip_handoff
  StrCpy $Receipt ""
  enable_quiet:
  StrCpy $QuietUpdate 1
  SetSilent silent
  skip_handoff:
  ClearErrors
  Return
  invalid_handoff:
  SetErrorLevel 3
  Abort
FunctionEnd

Function WriteReceipt
  StrCmp $Receipt "" receipt_done
  System::Call 'kernel32::GetFileAttributesW(w "$LOCALAPPDATA\GooseDesk") i .r0'
  IntOp $0 $0 & 0x410
  StrCmp $0 16 0 receipt_done
  System::Call 'kernel32::GetFileAttributesW(w "$LOCALAPPDATA\GooseDesk\updates") i .r0'
  IntOp $0 $0 & 0x410
  StrCmp $0 16 0 receipt_done
  !insertmacro SafeRegularFile "$LOCALAPPDATA\GooseDesk\updates\in-app-result.new" "no" "receipt_done"
  !insertmacro SafeRegularFile "$LOCALAPPDATA\GooseDesk\updates\in-app-result.txt" "no" "receipt_done"
  ClearErrors
  FileOpen $R7 "$LOCALAPPDATA\GooseDesk\updates\in-app-result.new" w
  IfErrors receipt_done
  FileWrite $R7 "$Receipt|${APP_VERSION}|$Stage"
  FileClose $R7
  ; Publish after fully writing/closing the message. Never accepts a path.
  System::Call 'kernel32::MoveFileExW(w "$LOCALAPPDATA\GooseDesk\updates\in-app-result.new", w "$LOCALAPPDATA\GooseDesk\updates\in-app-result.txt", i 9) i .r0'
  receipt_done:
FunctionEnd

Function WaitForUpdatingApp
  StrCmp $WaitPid "" no_wait
  System::Call 'kernel32::OpenProcess(i 0x00100000, i 0, i $WaitPid) p .r6 ?e'
  Pop $7
  ${If} $6 = 0
    ; ERROR_INVALID_PARAMETER indicates the requested PID already exited.
    ${If} $7 = 87
      Goto no_wait
    ${EndIf}
    Goto failed_wait
  ${EndIf}
  StrCmp $QuietUpdate 1 0 wait_for_pid
  StrCpy $Stage "ready"
  Call WriteReceipt
  wait_for_pid:
  System::Call 'kernel32::WaitForSingleObject(p r6, i 30000) i .r7'
  System::Call 'kernel32::CloseHandle(p r6)'
  StrCmp $7 0 no_wait
  failed_wait:
  StrCpy $Stage "failed"
  Call WriteReceipt
  MessageBox MB_ICONEXCLAMATION|MB_OK "$(UpdateWait)" /SD IDOK
  SetErrorLevel 3
  Abort
  no_wait:
  StrCpy $CanRelaunch 1
  ClearErrors
FunctionEnd

Function RestartInstalled
  ; Launch the fixed verified installation location, not a shortcut/command or a
  ; path received from the update. Never restart while the old process is alive.
  ClearErrors
  StrCmp $CanRelaunch 1 0 restart_done
  !insertmacro CheckPayloads ""
  StrCmp $SafePayload 1 0 restart_failure
  IfFileExists "$INSTDIR\app\GooseDesk.exe" 0 restart_failure
  SetOutPath "$INSTDIR\app"
  Exec '"$INSTDIR\app\GooseDesk.exe"'
  IfErrors restart_failure
  Return
  restart_failure:
  StrCpy $Stage "failed"
  Call WriteReceipt
  ; No app window can report this rare error; show an error, not the Setup wizard.
  MessageBox MB_ICONSTOP|MB_OK "$(Failed)"
  restart_done:
FunctionEnd
!endif

; Shared by installer and uninstaller. Every used directory lies on a fixed local
; drive and no existing ancestor is a symlink/reparse point or ordinary file.
!macro DefineCheckRoot Prefix
Function ${Prefix}CheckRoot
  StrCpy $SafeRoot 0
  StrCpy $0 $INSTDIR 3
  StrCpy $1 $0 2 1
  StrCmp $1 ":\" 0 validate_done
  System::Call 'kernel32::GetDriveTypeW(w r0) i .r1'
  StrCmp $1 3 0 validate_done
  ; Native normalization is lexical and also works for a not-yet-created path.
  ; NSIS GetFullPathName probes the filesystem, so don't use it here.
  System::Call 'kernel32::GetFullPathNameW(w "$INSTDIR", i ${NSIS_MAX_STRLEN}, w .r1, p 0) i .r3'
  StrCmp $3 0 validate_done
  IntCmp $3 ${NSIS_MAX_STRLEN} validate_done 0 validate_done
  trim_separator:
  StrLen $3 $1
  IntCmp $3 3 validate_done validate_done 0
  StrCpy $4 $1 1 -1
  StrCmp $4 "\" 0 have_normal_path
  StrCpy $1 $1 -1
  Goto trim_separator
  have_normal_path:
  StrCpy $INSTDIR $1
  ${GetFileName} $1 $2
  StrCmp $2 "GooseDesk" 0 validate_done
  ; Do not write under Windows, Program Files, or Program Files (x86), even if
  ; running with elevated rights. Prefix matches include a directory delimiter.
  StrCmp $INSTDIR "$LOCALAPPDATA\GooseDesk" validate_done
  StrCpy $R5 "$LOCALAPPDATA\GooseDesk\"
  StrLen $3 $R5
  StrCpy $4 $INSTDIR $3
  StrCmp $4 $R5 validate_done
  StrCpy $R5 "$WINDIR\"
  StrLen $3 $R5
  StrCpy $4 $INSTDIR $3
  StrCmp $4 $R5 validate_done
  StrCpy $R5 "$PROGRAMFILES64\"
  StrLen $3 $R5
  StrCpy $4 $INSTDIR $3
  StrCmp $4 $R5 validate_done
  StrCpy $R5 "$PROGRAMFILES32\"
  StrLen $3 $R5
  StrCpy $4 $INSTDIR $3
  StrCmp $4 $R5 validate_done
  StrCpy $2 $INSTDIR
  ancestors:
  System::Call 'kernel32::GetFileAttributesW(w r2) i .r3 ?e'
  Pop $4
  StrCmp $3 -1 path_missing
  IntOp $4 $3 & 0x410
  StrCmp $4 16 0 validate_done
  ; Reject aliases such as PROGRA~1, not just the obvious protected spelling.
  System::Call 'kernel32::GetLongPathNameW(w r2, w .r1, i ${NSIS_MAX_STRLEN}) i .r4'
  StrCmp $4 0 validate_done
  StrCmp $1 $2 0 validate_done
  Goto next_parent
  path_missing:
  StrCmp $4 2 next_parent
  StrCmp $4 3 next_parent validate_done
  next_parent:
  ${GetParent} $2 $3
  StrLen $4 $3
  IntCmp $4 3 all_safe all_safe 0
  StrCmp $3 $2 validate_done
  StrCpy $2 $3
  Goto ancestors
  all_safe:
  StrCpy $SafeRoot 1
  validate_done:
FunctionEnd
!macroend

!insertmacro DefineCheckRoot ""
!insertmacro DefineCheckRoot "un."

; Refuse any directory reparse point in managed payloads before rename, removal
; or recovery. No arbitrary target is recursively traversed. Bound the scan to
; prevent an unrelated/very large directory from being treated as a payload.
!macro DefinePayloadScanner Prefix
Function ${Prefix}ScanPayload
  Exch $R0
  Push $R1
  Push $R2
  Push $R3
  Push $1
  StrCmp $SafePayload 1 0 scan_done
  IntOp $Budget $Budget - 1
  IntCmp $Budget 0 scan_bad scan_bad 0
  System::Call 'kernel32::GetFileAttributesW(w "$R0") i .r1 ?e'
  Pop $R2
  StrCmp $1 -1 scan_absent
  IntOp $R2 $1 & 0x400
  StrCmp $R2 0 0 scan_bad
  IntOp $R2 $1 & 16
  StrCmp $R2 16 0 scan_done
  FindFirst $R1 $R2 "$R0\*"
  IfErrors scan_bad
  scan_entry:
  StrCmp $R2 "" scan_close
  StrCmp $R2 "." scan_next
  StrCmp $R2 ".." scan_next
  StrCpy $R3 "$R0\$R2"
  Push $R3
  Call ${Prefix}ScanPayload
  StrCmp $SafePayload 1 0 scan_close
  scan_next:
  FindNext $R1 $R2
  IfErrors scan_close
  Goto scan_entry
  scan_close:
  FindClose $R1
  Goto scan_done
  scan_absent:
  StrCmp $R2 2 scan_done
  StrCmp $R2 3 scan_done scan_bad
  scan_bad:
  StrCpy $SafePayload 0
  scan_done:
  Pop $1
  Pop $R3
  Pop $R2
  Pop $R1
  Pop $R0
FunctionEnd
!macroend

!insertmacro DefinePayloadScanner ""
!insertmacro DefinePayloadScanner "un."



Function CheckDestination
  Call CheckRoot
  StrCmp $SafeRoot 1 0 bad_destination
  StrCmp $Existing 1 target_valid
  IfFileExists "$INSTDIR\." 0 target_valid
  FindFirst $R7 $R8 "$INSTDIR\*"
  IfErrors bad_destination
  names:
  StrCmp $R8 "" empty_destination
  StrCmp $R8 "." next_name
  StrCmp $R8 ".." next_name
  FindClose $R7
  Goto bad_destination
  next_name:
  FindNext $R7 $R8
  IfErrors empty_destination
  Goto names
  empty_destination:
  FindClose $R7
  target_valid:
  Return
  bad_destination:
  !ifdef NATIVE_APP
    StrCpy $Stage "failed"
    Call WriteReceipt
    ${If} $QuietUpdate = 1
    ${AndIf} $CanRelaunch = 1
      ; Identity of a once-valid path was lost. No executable found there is trusted.
      MessageBox MB_ICONSTOP|MB_OK "$(BadDestination)"
      SetErrorLevel 4
      Abort
    ${EndIf}
  !endif
  MessageBox MB_ICONEXCLAMATION|MB_OK "$(BadDestination)" /SD IDOK
  SetErrorLevel 4
  Abort
FunctionEnd

Function DirectoryPre
  StrCmp $Existing 1 0 show_directory
  Abort
  show_directory:
FunctionEnd



Function un.HashExecutable
  ; The NSIS temporary uninstaller is a byte copy. Bind it to the registered
  ; original rather than deleting whatever a caller supplied as _?=.
  Exch $0
  Push $1
  Push $2
  Push $3
  Push $4
  Push $5
  Push $6
  Push $7
  Push $8
  Push $9
  StrCpy $9 ""
  System::Call 'kernel32::CreateFileW(w r0, i 0x80000000, i 1, p 0, i 3, i 0x200000, p 0) p .r1'
  StrCmp $1 -1 hash_done
  System::Call 'kernel32::GetFileSize(p r1, p 0) i .r2'
  IntCmp $2 0 hash_close hash_close 0
  IntCmp $2 2097152 0 0 hash_close
  System::Call 'kernel32::CreateFileMappingW(p r1, p 0, i 2, i 0, i 0, p 0) p .r3'
  StrCmp $3 0 hash_close
  System::Call 'kernel32::MapViewOfFile(p r3, i 4, i 0, i 0, p 0) p .r4'
  StrCmp $4 0 hash_map_close
  System::Alloc 32
  Pop $8
  StrCmp $8 0 hash_unmap
  StrCpy $5 32
  System::Call 'crypt32::CryptHashCertificate2(w "SHA256", i 0, p 0, p r4, i r2, p r8, *i r5) i .r6'
  StrCmp $6 0 hash_free
  StrCpy $7 128
  System::Call 'crypt32::CryptBinaryToStringW(p r8, i 32, i 0x4000000C, w .r9, *i r7) i .r6'
  StrCmp $6 0 0 hash_free
  StrCpy $9 ""
  hash_free:
  System::Free $8
  hash_unmap:
  System::Call 'kernel32::UnmapViewOfFile(p r4)'
  hash_map_close:
  System::Call 'kernel32::CloseHandle(p r3)'
  hash_close:
  System::Call 'kernel32::CloseHandle(p r1)'
  hash_done:
  StrCpy $0 $9
  Pop $9
  Pop $8
  Pop $7
  Pop $6
  Pop $5
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Exch $0
FunctionEnd

Function .onInit
  SetShellVarContext current
  SetRegView 64
  ; Ignore /D. A new manual destination is accepted only through Directory page.
  StrCpy $INSTDIR "$LOCALAPPDATA\Programs\GooseDesk"
  ReadRegStr $R0 HKCU "${UNINSTALL_KEY}" "InstallLocation"
  StrCmp $R0 "" fresh_install
  StrCpy $INSTDIR $R0
  Call CheckRoot
  StrCmp $SafeRoot 1 0 invalid_install
  ; The marker is required on new custom installs. The previously supported
  ; default path is allowed for existing unmarked versions and recovery.
  StrCmp $INSTDIR "$LOCALAPPDATA\Programs\GooseDesk" registered_install
  !insertmacro SafeRegularFile "$INSTDIR\.goosedesk-install" "yes" "invalid_install"
  FileOpen $R7 "$INSTDIR\.goosedesk-install" r
  IfErrors invalid_install
  FileRead $R7 $R8 12
  FileClose $R7
  StrCmp $R8 "GooseDesk" 0 invalid_install
  registered_install:
  !insertmacro SafeRegularFile "$INSTDIR\Uninstall.exe" "yes" "invalid_install"
  StrCpy $Existing 1
  fresh_install:
  !ifdef NATIVE_APP
    Call ParseHandoff
  !endif
  !insertmacro InitCommon
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_ICONEXCLAMATION|MB_OK "$(Unsupported)" /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
  !ifdef NATIVE_APP
    Call RequireWebView2
    ${If} $QuietUpdate = 1
      Call CheckDestination
      !insertmacro SafeRegularFile "$INSTDIR\.goosedesk-install" "no" "quiet_preflight_failed"
      !insertmacro SafeRegularFile "$INSTDIR\Uninstall.exe" "yes" "quiet_preflight_failed"
      !insertmacro CheckPayloads ""
      StrCmp $SafePayload 1 0 quiet_preflight_failed
    ${EndIf}
    Call WaitForUpdatingApp
  !endif
  Return
  !ifdef NATIVE_APP
    quiet_preflight_failed:
    StrCpy $Stage "failed"
    Call WriteReceipt
    SetErrorLevel 4
    Abort
  !endif
  invalid_install:
  MessageBox MB_ICONEXCLAMATION|MB_OK "$(BadDestination)" /SD IDOK
  SetErrorLevel 4
  Abort
FunctionEnd

Function un.onInit
  !insertmacro InitCommon
  ; The standard copied uninstaller adds a trailing slash; normalize both
  ; its original target and the independently recorded registry directory.
  Call un.CheckRoot
  StrCmp $SafeRoot 1 0 uninstall_refused
  StrCpy $R0 $INSTDIR
  ReadRegStr $INSTDIR HKCU "${UNINSTALL_KEY}" "InstallLocation"
  Call un.CheckRoot
  StrCmp $SafeRoot 1 0 uninstall_refused
  StrCmp $R0 $INSTDIR 0 uninstall_refused
  !insertmacro SafeRegularFile "$INSTDIR\Uninstall.exe" "yes" "uninstall_refused"
  !insertmacro SafeRegularFile "$EXEPATH" "yes" "uninstall_refused"
  StrCmp $INSTDIR "$LOCALAPPDATA\Programs\GooseDesk" check_binary
  !insertmacro SafeRegularFile "$INSTDIR\.goosedesk-install" "yes" "uninstall_refused"
  FileOpen $R7 "$INSTDIR\.goosedesk-install" r
  IfErrors uninstall_refused
  FileRead $R7 $R8 12
  FileClose $R7
  StrCmp $R8 "GooseDesk" 0 uninstall_refused
  check_binary:
  Push "$EXEPATH"
  Call un.HashExecutable
  Pop $R1
  Push "$INSTDIR\Uninstall.exe"
  Call un.HashExecutable
  Pop $R2
  StrCmp $R1 "" uninstall_refused
  StrCmp $R1 $R2 un_ready
  uninstall_refused:
  SetErrorLevel 4
  Abort
  un_ready:
FunctionEnd

Function LaunchGooseDesk
  ExecShell "open" "$SMPROGRAMS\GooseDesk.lnk"
FunctionEnd

Section "GooseDesk" SecApp
  Call CheckDestination
  !insertmacro SafeRegularFile "$INSTDIR\.goosedesk-install" "no" "unsafe_payload"
  !insertmacro SafeRegularFile "$INSTDIR\Uninstall.exe" "no" "unsafe_payload"
  !insertmacro CheckPayloads ""
  StrCmp $SafePayload 1 0 unsafe_payload
  !insertmacro CheckInstalledApp "$INSTDIR\app" "problem"
  !insertmacro CheckInstalledApp "$INSTDIR\app.old" "problem"

  SetOutPath "$INSTDIR"
  ; Recover a previous interruption between directory renames.
  IfFileExists "$INSTDIR\app\." stage
  IfFileExists "$INSTDIR\app.old\." 0 stage
  ClearErrors
  Rename "$INSTDIR\app.old" "$INSTDIR\app"
  IfErrors problem

  stage:
  ClearErrors
  RMDir /r "$INSTDIR\app.new"
  IfFileExists "$INSTDIR\app.new\." problem
  ClearErrors
  SetOutPath "$INSTDIR\app.new"
  SetOverwrite on
  File "${STAGE_DIR}/${ACTIVE_EXE}"
  !ifdef WITH_WEBVIEW2_LOADER
    File "${STAGE_DIR}/WebView2Loader.dll"
  !endif
  !ifndef NATIVE_APP
    File "${STAGE_DIR}/Start-GooseDesk.cmd"
  !endif
  File "${STAGE_DIR}/README.md"
  SetOutPath "$INSTDIR\app.new\web"
  File /r /x ".trunk-lock" "${STAGE_DIR}/web/*"
  IfErrors problem
  IfFileExists "$INSTDIR\app.new\${ACTIVE_EXE}" 0 problem
  IfFileExists "$INSTDIR\app.new\web\index.html" 0 problem
  SetOutPath "$INSTDIR"
  !insertmacro CheckInstalledApp "$INSTDIR\app" "problem"

  ; Activate the new payload with directory renames. If the switch is
  ; interrupted, the existing installation can be restored from app.old.
  RMDir /r "$INSTDIR\app.old"
  IfFileExists "$INSTDIR\app.old\." problem
  IfFileExists "$INSTDIR\app\." 0 activate
  ClearErrors
  Rename "$INSTDIR\app" "$INSTDIR\app.old"
  IfErrors problem
  activate:
  ClearErrors
  Rename "$INSTDIR\app.new" "$INSTDIR\app"
  IfErrors restore_original

  WriteUninstaller "$INSTDIR\Uninstall.exe"
  IfErrors restore_original
  FileOpen $R7 "$INSTDIR\.goosedesk-install" w
  IfErrors restore_original
  FileWrite $R7 "GooseDesk"
  FileClose $R7
  SetOutPath "$INSTDIR\app"
  !ifdef NATIVE_APP
    CreateShortCut "$SMPROGRAMS\GooseDesk.lnk" "$INSTDIR\app\${ACTIVE_EXE}" "" "$INSTDIR\app\${ACTIVE_EXE}" 0 SW_SHOWNORMAL "" "GooseDesk"
  !else
    CreateShortCut "$SMPROGRAMS\GooseDesk.lnk" "$SYSDIR\cmd.exe" '/D /C ""$INSTDIR\app\Start-GooseDesk.cmd""' "$INSTDIR\app\${ACTIVE_EXE}" 0 SW_SHOWNORMAL "" "GooseDesk"
  !endif
  IfErrors restore_original
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "GooseDesk"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "GooseDesk"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" '"$INSTDIR\app\${ACTIVE_EXE}"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  IfErrors restore_original
  SetOutPath "$INSTDIR"
  RMDir /r "$INSTDIR\app.old"
  Goto completed

  restore_original:
  SetOutPath "$INSTDIR"
  IfFileExists "$INSTDIR\app.old\." 0 problem
  ; The failed rename leaves app.new intact. If app exists, that is the
  ; newly activated payload and can be moved out before restoring.
  IfFileExists "$INSTDIR\app\." 0 restore_old
  ClearErrors
  Rename "$INSTDIR\app" "$INSTDIR\app.new"
  IfErrors problem
  restore_old:
  Rename "$INSTDIR\app.old" "$INSTDIR\app"

  problem:
  SetOutPath "$INSTDIR"
  RMDir /r "$INSTDIR\app.new"
  !ifdef NATIVE_APP
    ${If} $QuietUpdate = 1
      StrCpy $Stage "failed"
      Call WriteReceipt
      Call RestartInstalled
      SetErrorLevel 1
      Abort
    ${EndIf}
  !endif
  MessageBox MB_ICONSTOP|MB_OK "$(Failed)" /SD IDOK
  SetErrorLevel 1
  Abort
  unsafe_payload:
  !ifdef NATIVE_APP
    StrCpy $Stage "failed"
    Call WriteReceipt
  !endif
  ; No fallback executable is launched from an unsafe payload.
  MessageBox MB_ICONSTOP|MB_OK "$(BadDestination)"
  SetErrorLevel 4
  Abort
  completed:
  !ifdef NATIVE_APP
    ; Invalidate only the two updated items; do not recreate pins or reset caches.
    System::Call 'shell32::SHChangeNotify(i 0x2000, i 5, w "$INSTDIR\app\GooseDesk.exe", p 0)'
    System::Call 'shell32::SHChangeNotify(i 0x2000, i 5, w "$SMPROGRAMS\GooseDesk.lnk", p 0)'
    ${If} $QuietUpdate = 1
      StrCpy $Stage "applied"
      Call WriteReceipt
      Call RestartInstalled
    ${EndIf}
  !endif
SectionEnd

Section "Uninstall"
  !insertmacro SafeRegularFile "$INSTDIR\.goosedesk-install" "no" "removal_failed"
  !insertmacro SafeRegularFile "$INSTDIR\Uninstall.exe" "yes" "removal_failed"
  !insertmacro CheckPayloads "un."
  StrCmp $SafePayload 1 0 removal_failed
  !insertmacro CheckInstalledApp "$INSTDIR\app" ""
  !insertmacro CheckInstalledApp "$INSTDIR\app.old" ""
  SetOutPath "$TEMP"
  RMDir /r "$INSTDIR\app"
  RMDir /r "$INSTDIR\app.old"
  RMDir /r "$INSTDIR\app.new"
  IfFileExists "$INSTDIR\app\." removal_failed
  IfFileExists "$INSTDIR\app.old\." removal_failed
  IfFileExists "$INSTDIR\app.new\." removal_failed
  Delete "$SMPROGRAMS\GooseDesk.lnk"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  Delete "$INSTDIR\.goosedesk-install"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Goto removal_completed

  removal_failed:
  MessageBox MB_ICONSTOP|MB_OK "$(Failed)" /SD IDOK
  SetErrorLevel 1
  Abort
  removal_completed:
  ; No database, backup, export or application data is ever removed.
SectionEnd
