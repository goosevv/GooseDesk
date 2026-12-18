# -*- coding: utf-8 -*-
; GooseDesk per-user installer. The data directory is never a target.
Unicode true
!include MUI2.nsh
!include LogicLib.nsh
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
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\GooseDesk"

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

!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "$(WelcomeTitle)"
!define MUI_WELCOMEPAGE_TEXT "$(WelcomeText)"
!insertmacro MUI_PAGE_WELCOME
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
LangString WelcomeText ${LANG_ENGLISH} "This wizard installs GooseDesk for your Windows account. No administrator access or sign-in is required.$\r$\n$\r$\nUpdating? Close the GooseDesk server window first. Your saved projects are kept."
LangString WelcomeText ${LANG_RUSSIAN} "GooseDesk устанавливается только для вашего пользователя Windows. Права администратора и вход не нужны.$\r$\n$\r$\nПри обновлении сначала закройте окно сервера GooseDesk. Ваши проекты сохранятся."
LangString WelcomeText ${LANG_UKRAINIAN} "GooseDesk встановлюється лише для вашого користувача Windows. Права адміністратора та вхід не потрібні.$\r$\n$\r$\nПеред оновленням закрийте вікно сервера GooseDesk. Ваші проєкти буде збережено."
LangString RunText ${LANG_ENGLISH} "Open GooseDesk"
LangString RunText ${LANG_RUSSIAN} "Открыть GooseDesk"
LangString RunText ${LANG_UKRAINIAN} "Відкрити GooseDesk"
LangString Unsupported ${LANG_ENGLISH} "GooseDesk requires 64-bit Windows 10 or newer."
LangString Unsupported ${LANG_RUSSIAN} "Для GooseDesk нужна 64-битная Windows 10 или новее."
LangString Unsupported ${LANG_UKRAINIAN} "Для GooseDesk потрібна 64-розрядна Windows 10 або новіша."
LangString AlreadyRunning ${LANG_ENGLISH} "Another GooseDesk setup is already open. Finish it first."
LangString AlreadyRunning ${LANG_RUSSIAN} "Установщик GooseDesk уже открыт. Сначала закройте его."
LangString AlreadyRunning ${LANG_UKRAINIAN} "Інсталятор GooseDesk вже відкрито. Спочатку закрийте його."
LangString CloseServer ${LANG_ENGLISH} "Close the GooseDesk server window and try again. The current app and projects have not been overwritten."
LangString CloseServer ${LANG_RUSSIAN} "Закройте окно сервера GooseDesk и попробуйте снова. Текущая программа и проекты не перезаписаны."
LangString CloseServer ${LANG_UKRAINIAN} "Закрийте вікно сервера GooseDesk і спробуйте ще раз. Поточну програму та проєкти не перезаписано."
LangString Failed ${LANG_ENGLISH} "GooseDesk Setup could not finish. Your project database was not touched. Check disk space and close the GooseDesk server before retrying."
LangString Failed ${LANG_RUSSIAN} "Не удалось завершить установку GooseDesk. База проектов не изменена. Проверьте свободное место и закройте окно сервера перед повтором."
LangString Failed ${LANG_UKRAINIAN} "Не вдалося завершити встановлення GooseDesk. Базу проєктів не змінено. Перевірте вільне місце та закрийте вікно сервера перед повтором."

!macro InitCommon
  SetShellVarContext current
  SetRegView 64
  ; Fixed, known application directory. Never accept /D to redirect this
  ; user's update/uninstall at unrelated folders.
  StrCpy $INSTDIR "$LOCALAPPDATA\Programs\GooseDesk"
  System::Call 'kernel32::CreateMutexW(p 0, i 0, w "Local\GooseDeskSetupLock") p .r0 ?e'
  Pop $1
  ${If} $0 = 0
  ${OrIf} $1 = 183
    MessageBox MB_ICONEXCLAMATION|MB_OK "$(AlreadyRunning)" /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
!macroend

!macro CheckAppCanBeMoved AppDir
  ${If} ${FileExists} "${AppDir}\goosedesk-server.exe"
    ; A running or locked executable cannot be opened for exclusive write.
    System::Call 'kernel32::CreateFileW(w "${AppDir}\goosedesk-server.exe", i 0xC0000000, i 0, p 0, i 3, i 0x80, p 0) p .r0'
    ${If} $0 = -1
      MessageBox MB_ICONEXCLAMATION|MB_OK "$(CloseServer)" /SD IDOK
      SetErrorLevel 1
      Abort
    ${EndIf}
    System::Call 'kernel32::CloseHandle(p r0)'
  ${EndIf}
!macroend

Function .onInit
  !insertmacro InitCommon
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_ICONEXCLAMATION|MB_OK "$(Unsupported)" /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
FunctionEnd

Function un.onInit
  !insertmacro InitCommon
FunctionEnd

Function LaunchGooseDesk
  ExecShell "open" "$SMPROGRAMS\GooseDesk.lnk"
FunctionEnd

Section "GooseDesk" SecApp
  !insertmacro CheckAppCanBeMoved "$INSTDIR\app"
  !insertmacro CheckAppCanBeMoved "$INSTDIR\app.old"

  SetOutPath "$INSTDIR"
  ; Recover a previous interruption between directory renames.
  IfFileExists "$INSTDIR\app\goosedesk-server.exe" stage
  IfFileExists "$INSTDIR\app.old\goosedesk-server.exe" 0 stage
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
  File "${STAGE_DIR}/goosedesk-server.exe"
  File "${STAGE_DIR}/Start-GooseDesk.cmd"
  File "${STAGE_DIR}/README.md"
  SetOutPath "$INSTDIR\app.new\web"
  File /r /x ".trunk-lock" "${STAGE_DIR}/web/*"
  IfErrors problem
  IfFileExists "$INSTDIR\app.new\goosedesk-server.exe" 0 problem
  IfFileExists "$INSTDIR\app.new\web\index.html" 0 problem
  SetOutPath "$INSTDIR"
  !insertmacro CheckAppCanBeMoved "$INSTDIR\app"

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
  SetOutPath "$INSTDIR\app"
  CreateShortCut "$SMPROGRAMS\GooseDesk.lnk" "$SYSDIR\cmd.exe" '/D /C ""$INSTDIR\app\Start-GooseDesk.cmd""' "$INSTDIR\app\goosedesk-server.exe" 0 SW_SHOWNORMAL "" "GooseDesk"
  IfErrors restore_original
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "GooseDesk"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "GooseDesk"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" '"$INSTDIR\app\goosedesk-server.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  SetOutPath "$INSTDIR"
  RMDir /r "$INSTDIR\app.old"
  Goto completed

  restore_original:
  SetOutPath "$INSTDIR"
  IfFileExists "$INSTDIR\app.old\goosedesk-server.exe" 0 problem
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
  MessageBox MB_ICONSTOP|MB_OK "$(Failed)" /SD IDOK
  SetErrorLevel 1
  Abort
  completed:
SectionEnd

Section "Uninstall"
  !insertmacro CheckAppCanBeMoved "$INSTDIR\app"
  !insertmacro CheckAppCanBeMoved "$INSTDIR\app.old"
  SetOutPath "$TEMP"
  RMDir /r "$INSTDIR\app"
  RMDir /r "$INSTDIR\app.old"
  RMDir /r "$INSTDIR\app.new"
  IfFileExists "$INSTDIR\app\." removal_failed
  IfFileExists "$INSTDIR\app.old\." removal_failed
  IfFileExists "$INSTDIR\app.new\." removal_failed
  Delete "$SMPROGRAMS\GooseDesk.lnk"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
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
