; M.A.X.: Beyond Rust Horizon - portable Windows installer (NSIS 3.x).
;
; Design: docs/development/distro-installers.md sections B and D (owner
; decision 2026-12-12). The package ships the client and its small project
; assets only: the original game data (MAX.RES, COLOR.PAL, the maps, the media
; and the missions) is NOT packaged. The game is installed into a subfolder of
; the original M.A.X. folder and reads the original in place.
;
; The wizard uses the stock MUI2 pages only: no custom bitmaps, banners, header
; art or skin. Only the page and section texts are project-specific; the
; language dialog, the pages and all controls are MUI's own screens. The setup
; and the uninstaller carry the project icon (game-icon.ico) as their
; executable icon (owner decision 2026-12-13).
;
; How the client finds the original after the install: the client resolves its
; catalog from the launch working folder (distro-installers.md section B), so
; the desktop shortcut, play.cmd and the finish-page launch all set the
; working folder to the install folder and the client finds MAX.RES in its
; parent folder. The install folder is the player-data root: --user-dir names it
; explicitly, so saves/, missions/ and preferences.ini stay in the install folder
; and never land next to the original MAX.RES. The uninstaller never removes
; them (installer/README.md, "Where the player data goes").

Unicode true

!define PRODUCT "M.A.X.: Beyond Rust Horizon"
!define VERSION "0.1.28a"
!define INSTALL_SUBDIR "BRH"
!define SHORTCUT_LINK "$DESKTOP\MAX - Beyond Rust Horizon.lnk"
!define LAUNCH_ARGS '--patches $\"$INSTDIR\PATCHES.RES$\" --user-dir $\"$INSTDIR$\"'

; The setup.exe and uninstaller icons. They are read from the installer project
; folder, so a build never depends on the current working directory.
!define MUI_ICON "${__FILEDIR__}\game-icon.ico"
!define MUI_UNICON "${MUI_ICON}"

!ifndef STAGE
  !define STAGE "stage\game"
!endif
!ifndef OUTFILE
  !define OUTFILE "dist\MAXGAME-0.1.28a-setup.exe"
!endif

!include "MUI2.nsh"
!include "LogicLib.nsh"

Name "${PRODUCT} ${VERSION}"
Caption "${PRODUCT} ${VERSION}"
UninstallCaption "Uninstall ${PRODUCT} ${VERSION}"
OutFile "${OUTFILE}"
; The default is replaced in .onInit when the original game folder is found.
InstallDir "$DOCUMENTS\${INSTALL_SUBDIR}"
RequestExecutionLevel user
SetCompressor /SOLID lzma
SetCompressorDictSize 64
SetDatablockOptimize on
CRCCheck on
XPStyle on

VIProductVersion "0.1.28.0"
VIAddVersionKey "ProductName" "${PRODUCT}"
VIAddVersionKey "FileDescription" "${PRODUCT} setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Free non-commercial fan remake; game assets (c) Interplay 1996"

; --- Language strings

; The numeric language ids (1033 English, 1049 Russian) are used because the
; strings are declared before the MUI pages; MUI_LANGUAGE is inserted after the
; pages, as MUI requires.

LangString BrhWelcomeTitle 1033 "M.A.X.: Beyond Rust Horizon ${VERSION}"
LangString BrhWelcomeTitle 1049 "M.A.X.: Beyond Rust Horizon ${VERSION}"
LangString BrhWelcomeText 1033 "This is a free, non-commercial fan remake of M.A.X.: Mechanized Assault & Exploration. The game assets are (c) Interplay 1996; the project is not affiliated with or endorsed by the rights holder.$\r$\n$\r$\nThe package contains the client only. The original game data (MAX.RES, COLOR.PAL, maps, media and missions) is used in place and is not copied: the game is installed into a subfolder of the original M.A.X. folder, so the folder you choose must be inside it (the parent folder must contain MAX.RES).$\r$\n$\r$\nPlayer data (saves, missions, preferences.ini) is written into the install folder, never next to the original MAX.RES; the uninstaller keeps it."
LangString BrhWelcomeText 1049 "Это бесплатный некоммерческий фан-ремейк игры M.A.X.: Mechanized Assault & Exploration. Игровые ассеты (c) Interplay 1996; проект не связан с правообладателем и не одобрен им.$\r$\n$\r$\nВ пакете только клиент. Данные оригинальной игры (MAX.RES, COLOR.PAL, карты, медиа и миссии) используются на месте и не копируются: игра устанавливается в подкаталог каталога оригинальной игры, поэтому выбранный каталог должен находиться внутри него (в родительском каталоге должен быть MAX.RES).$\r$\n$\r$\nДанные игрока (сейвы, миссии, preferences.ini) пишутся в каталог установки, а не рядом с MAX.RES оригинала; деинсталлятор их сохраняет."

LangString BrhDirNote 1033 "Choose a subfolder of the original M.A.X. folder, for example C:\MAX\BRH. The parent folder must contain MAX.RES: the game reads the original data there and does not copy it.$\r$\n$\r$\nSaves, missions and preferences.ini are kept in this install folder.$\r$\n$\r$\nAn upgrade over an existing installation replaces the client files; settings.jsonc is kept."
LangString BrhDirNote 1049 "Выберите подкаталог каталога оригинальной игры, например C:\MAX\BRH. В родительском каталоге должен быть MAX.RES: игра читает данные оригинала там и не копирует их.$\r$\n$\r$\nСейвы, миссии и preferences.ini хранятся в этом каталоге установки.$\r$\n$\r$\nОбновление поверх существующей установки заменяет файлы клиента; settings.jsonc сохраняется."

LangString BrhBadParent 1033 "The chosen folder is not inside the original M.A.X. folder: the parent folder does not contain MAX.RES.$\r$\n$\r$\nChoose a subfolder of the original game folder, for example C:\MAX\BRH."
LangString BrhBadParent 1049 "Выбранный каталог не находится внутри каталога оригинальной игры: в родительском каталоге нет MAX.RES.$\r$\n$\r$\nВыберите подкаталог каталога оригинальной игры, например C:\MAX\BRH."

LangString BrhMissingFiles 1033 "Some files of the original M.A.X. folder are missing or invalid. The game may start with limited features; the installation is not blocked.$\r$\n$\r$\n"
LangString BrhMissingFiles 1049 "В каталоге оригинальной игры M.A.X. отсутствуют или повреждены некоторые файлы. Игра может запуститься с ограниченными возможностями; установка не блокируется.$\r$\n$\r$\n"
LangString BrhCheckMissing 1033 "The original M.A.X. folder is missing or has invalid files the remake reads:$\r$\n$\r$\n"
LangString BrhCheckMissing 1049 "В каталоге оригинальной игры M.A.X. отсутствуют или повреждены файлы, которые читает ремейк:$\r$\n$\r$\n"
LangString BrhCheckFailed 1033 "The original-file check could not be run (PowerShell is unavailable or the check failed). The installation continues; verify the original M.A.X. folder manually."
LangString BrhCheckFailed 1049 "Не удалось выполнить проверку файлов оригинала (PowerShell недоступен или проверка завершилась ошибкой). Установка продолжится; проверьте каталог оригинальной игры вручную."
LangString BrhCheckFailedCheck 1033 "The original-file check could not be run (PowerShell is unavailable or the check failed). Verify the original M.A.X. folder manually."
LangString BrhCheckFailedCheck 1049 "Не удалось выполнить проверку файлов оригинала (PowerShell недоступен или проверка завершилась ошибкой). Проверьте каталог оригинальной игры вручную."

LangString BrhFinishText 1033 "${PRODUCT} ${VERSION} has been installed into:$\r$\n$INSTDIR$\r$\n$\r$\nThe original game data is read from the parent folder. Saves, missions and preferences.ini are kept in this install folder."
LangString BrhFinishText 1049 "${PRODUCT} ${VERSION} установлена в каталог:$\r$\n$INSTDIR$\r$\n$\r$\nДанные оригинальной игры читаются из родительского каталога. Сейвы, миссии и preferences.ini хранятся в этом каталоге установки."

LangString BrhUninstNote 1033 "The client files in this folder and, when it was created, the desktop shortcut are removed. Saves, missions and preferences.ini in this install folder are kept — delete them manually if you no longer need them."
LangString BrhUninstNote 1049 "Будут удалены файлы клиента в этом каталоге и, если он создавался, ярлык на рабочем столе. Сейвы, миссии и preferences.ini в этом каталоге установки сохраняются — удалите их вручную, если они больше не нужны."

LangString SecGame 1033 "Game (required)"
LangString SecGame 1049 "Игра (обязательно)"
LangString SecGameDesc 1033 "game.exe, SDL3.dll, PATCHES.RES, maxint.json, the launcher, the docs and settings.jsonc (about 20 MB). The original game data is not copied."
LangString SecGameDesc 1049 "game.exe, SDL3.dll, PATCHES.RES, maxint.json, программа запуска, документация и settings.jsonc (около 20 МБ). Данные оригинальной игры не копируются."
LangString SecShortcut 1033 "Desktop shortcut"
LangString SecShortcut 1049 "Ярлык на рабочем столе"
LangString SecShortcutDesc 1033 "Creates the desktop shortcut only when this component is selected (or /SHORTCUT is passed); no other system entries are made."
LangString SecShortcutDesc 1049 "Ярлык на рабочем столе создаётся только при выборе этого компонента (или с ключом /SHORTCUT); других записей в системе нет."

; --- Pages: MUI2 stock screens (welcome -> folder -> components -> install -> finish)

!define MUI_WELCOMEPAGE_TITLE "$(BrhWelcomeTitle)"
!define MUI_WELCOMEPAGE_TEXT "$(BrhWelcomeText)"
!insertmacro MUI_PAGE_WELCOME

!define MUI_DIRECTORYPAGE_TEXT_TOP "$(BrhDirNote)"
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE BrhValidateInstallDir
!insertmacro MUI_PAGE_DIRECTORY

!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES

!define MUI_FINISHPAGE_RUN "$INSTDIR\game.exe"
!define MUI_FINISHPAGE_RUN_FUNCTION BrhRunGame
!define MUI_FINISHPAGE_TEXT "$(BrhFinishText)"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_WELCOME
!define MUI_UNCONFIRMPAGE_TEXT_TOP "$(BrhUninstNote)"
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH

!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Russian"

; --- Global variables

Var OriginalDir
Var CheckDir
Var CheckCode
Var CheckReport

; --- Sections (declared before the functions that use the section numbers)

Section "$(SecGame)" SecGame
    SectionIn RO

    ; Preflight: the install folder has to live next to the original data. In
    ; the wizard the directory page already validates it; a silent install
    ; (/S /D=<original>\<subfolder>) is checked here and refused with exit
    ; code 2 when the parent folder has no MAX.RES.
    ${IfNot} ${FileExists} "$INSTDIR\..\MAX.RES"
        ${If} ${Silent}
            SetErrorLevel 2
            Quit
        ${Else}
            Abort
        ${EndIf}
    ${EndIf}

    SetOutPath "$INSTDIR"

    File "${STAGE}\game.exe"
    File "${STAGE}\SDL3.dll"
    ; PATCHES.RES (mission descriptors/tables) and maxint.json (intro
    ; subtitles) are project assets, not part of the licensed original data,
    ; and the client cannot start without PATCHES.RES.
    File "${STAGE}\PATCHES.RES"
    File "${STAGE}\maxint.json"
    File "${STAGE}\play.cmd"
    File "${STAGE}\README.txt"
    File "${STAGE}\CHANGELOG.md"
    File "${STAGE}\LICENSE"
    File "${STAGE}\THIRD_PARTY_LICENSES.txt"

    ; The template is installed only when the player does not have settings
    ; yet, so an upgrade never overwrites the settings.
    IfFileExists "$INSTDIR\settings.jsonc" brh_keep_settings
    File "${STAGE}\settings.jsonc"
    brh_keep_settings:

    ; The intro subtitles are read next to MAXINT.MVE (the original folder), so
    ; the companion file is copied there on the first install. An existing file
    ; is never overwritten: it may belong to the player.
    IfFileExists "$INSTDIR\..\maxint.json" brh_keep_maxint
        CopyFiles /SILENT "$INSTDIR\maxint.json" "$INSTDIR\..\maxint.json"
    brh_keep_maxint:

    WriteUninstaller "$INSTDIR\uninstall.exe"
SectionEnd

Section /o "$(SecShortcut)" SecShortcut
    ; The shortcut carries the working folder and the PATCHES.RES argument, so
    ; the game starts exactly like play.cmd. It is the only artifact outside
    ; the install folder.
    CreateShortcut "${SHORTCUT_LINK}" "$INSTDIR\game.exe" "${LAUNCH_ARGS}" "$INSTDIR\game.exe" 0
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
    !insertmacro MUI_DESCRIPTION_TEXT ${SecGame} "$(SecGameDesc)"
    !insertmacro MUI_DESCRIPTION_TEXT ${SecShortcut} "$(SecShortcutDesc)"
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
    ; Remove the optional desktop shortcut. Nothing else outside $INSTDIR was
    ; ever created by this installer, so nothing else is touched.
    Delete "${SHORTCUT_LINK}"

    ; Client files and the shipped project assets.
    Delete "$INSTDIR\game.exe"
    Delete "$INSTDIR\SDL3.dll"
    Delete "$INSTDIR\PATCHES.RES"
    Delete "$INSTDIR\play.cmd"
    Delete "$INSTDIR\README.txt"
    Delete "$INSTDIR\CHANGELOG.md"
    Delete "$INSTDIR\LICENSE"
    Delete "$INSTDIR\THIRD_PARTY_LICENSES.txt"
    RMDir /r "$INSTDIR\logs"

    ; The companion maxint.json next to the original MAXINT.MVE stays: it is a
    ; project asset that the original game ignores, and the next install reuses
    ; it. The client's own copy in $INSTDIR goes with the installation.
    Delete "$INSTDIR\maxint.json"

    ; Settings belong to the installation and are removed with it. Player data
    ; (saves/, missions/, preferences.ini) is written into this install folder
    ; (--user-dir) and is deliberately left alone: RMDir below then fails and the
    ; folder stays with the player's files.
    Delete "$INSTDIR\settings.jsonc"
    Delete "$INSTDIR\uninstall.exe"
    RMDir "$INSTDIR"
SectionEnd

; --- Initialization

Function .onInit
    SetShellVarContext current

    ; Diagnostic mode: /CHECKORIGINAL checks the folder given with /D as the
    ; original game folder, shows the report unless silent, installs nothing and
    ; exits with the checker code (0 all files, 1 required missing, 2 only
    ; recommended missing, 3 the check could not run). It lets an unattended
    ; gate verify the packaged checker without driving the wizard pages.
    StrCpy $0 $CMDLINE
    StrCpy $1 "/CHECKORIGINAL"
    Call BrhHasSwitch
    ${If} $2 == "1"
        StrCpy $CheckDir "$INSTDIR"
        Call BrhRunCheck

        ${If} $CheckCode == "1"
            SetErrorLevel 1
        ${ElseIf} $CheckCode == "2"
            SetErrorLevel 2
        ${ElseIf} $CheckCode == "0"
            SetErrorLevel 0
        ${Else}
            SetErrorLevel 3
        ${EndIf}

        ${IfNot} ${Silent}
            ${If} $CheckCode == "1"
            ${OrIf} $CheckCode == "2"
                MessageBox MB_ICONEXCLAMATION|MB_OK "$(BrhCheckMissing)$CheckReport"
            ${ElseIf} $CheckCode != "0"
                MessageBox MB_ICONEXCLAMATION|MB_OK "$(BrhCheckFailedCheck)"
            ${EndIf}
        ${EndIf}
        Quit
    ${EndIf}

    ; Language selection (RU/EN) before the wizard pages. The portable install
    ; writes no registry, so the choice lives in memory only.
    !insertmacro MUI_LANGDLL_DISPLAY

    ; The desktop shortcut is opt-in: /SHORTCUT for unattended installs, the
    ; component on the components page for the wizard, and an existing shortcut
    ; is preselected so an upgrade keeps it.
    SectionSetFlags ${SecShortcut} 0
    StrCpy $0 $CMDLINE
    StrCpy $1 "/SHORTCUT"
    Call BrhHasSwitch
    ${If} $2 == "1"
        SectionSetFlags ${SecShortcut} ${SF_SELECTED}
    ${ElseIf} ${FileExists} "${SHORTCUT_LINK}"
        SectionSetFlags ${SecShortcut} ${SF_SELECTED}
    ${EndIf}

    ; Default install folder: <original>\<subfolder>. The original is probed
    ; through the GOG registry record and the usual install locations; when
    ; nothing is found the user picks the folder on the directory page.
    Call BrhDetectOriginal
    ${If} $OriginalDir != ""
        StrCpy $INSTDIR "$OriginalDir\${INSTALL_SUBDIR}"
    ${EndIf}
FunctionEnd

; Case-sensitive substring scan for a valueless command-line switch. FileFunc's
; GetOptions returns an empty result for switches without a value, so the
; portable installer parses its own /SHORTCUT flag.
Function BrhHasSwitch
    StrCpy $2 0
    StrCpy $3 0
    StrLen $6 $1
    ${Do}
        StrCpy $4 $0 1 $3
        ${If} $4 == ""
            ${ExitDo}
        ${EndIf}
        StrCpy $5 $0 $6 $3
        ${If} $5 == $1
            StrCpy $2 1
            ${ExitDo}
        ${EndIf}
        IntOp $3 $3 + 1
    ${Loop}
FunctionEnd

; Probes the original game folder: the GOG installer record (M.A.X. GOG id
; 1207663773), the folder the setup runs from and the usual install locations.
; The first folder that contains MAX.RES wins; the result is in $OriginalDir
; (empty when nothing was found).
Function BrhDetectOriginal
    StrCpy $OriginalDir ""

    ; GOG registers M.A.X. (GOG id 1207663773) as a 32-bit game, so the record
    ; lives in the 32-bit registry view, which NSIS reads by default; the 64-bit
    ; view is probed as well in case the game was installed by a 64-bit client.
    ReadRegStr $0 HKLM "SOFTWARE\GOG.com\Games\1207663773" "path"
    Call BrhTakeOriginal
    ReadRegStr $0 HKCU "SOFTWARE\GOG.com\Games\1207663773" "path"
    Call BrhTakeOriginal
    SetRegView 64
    ReadRegStr $0 HKLM "SOFTWARE\GOG.com\Games\1207663773" "path"
    Call BrhTakeOriginal
    ReadRegStr $0 HKCU "SOFTWARE\GOG.com\Games\1207663773" "path"
    Call BrhTakeOriginal
    SetRegView 32

    StrCpy $0 $EXEDIR
    Call BrhTakeOriginal
    StrCpy $0 "$EXEDIR\.."
    Call BrhTakeOriginal
    StrCpy $0 "$PROGRAMFILES64\MAX"
    Call BrhTakeOriginal
    StrCpy $0 "$PROGRAMFILES32\MAX"
    Call BrhTakeOriginal
    StrCpy $0 "$PROGRAMFILES64\Interplay\MAX"
    Call BrhTakeOriginal
    StrCpy $0 "$PROGRAMFILES32\Interplay\MAX"
    Call BrhTakeOriginal
    StrCpy $0 "C:\MAX"
    Call BrhTakeOriginal
    StrCpy $0 "C:\GAMES\MAX"
    Call BrhTakeOriginal
    StrCpy $0 "C:\GOG Games\M.A.X."
    Call BrhTakeOriginal
    StrCpy $0 "$DOCUMENTS\MAX"
    Call BrhTakeOriginal
    StrCpy $0 "$DESKTOP\MAX"
    Call BrhTakeOriginal
FunctionEnd

; Records $0 in $OriginalDir when it is a game data folder (MAX.RES) and no
; folder has been found yet.
Function BrhTakeOriginal
    ${If} $OriginalDir != ""
        Return
    ${EndIf}
    ${If} $0 == ""
        Return
    ${EndIf}
    ${If} ${FileExists} "$0\MAX.RES"
        StrCpy $OriginalDir $0
    ${EndIf}
FunctionEnd

; --- Directory page validation

; The install folder must be a subfolder of the original M.A.X. folder: its
; parent has to contain MAX.RES, otherwise the client cannot find the game data
; (the launcher passes no --data-dir, see the file header).
;
; After the parent check the folder page runs the original-files checker on the
; original folder. Missing files only produce a warning: the owner decision is
; that the installer warns instead of refusing the installation. The hard
; refusal stays limited to the parent MAX.RES, without which the client cannot
; resolve its catalog at all.
Function BrhValidateInstallDir
    ${If} $INSTDIR == ""
        MessageBox MB_ICONEXCLAMATION|MB_OK "$(BrhBadParent)"
        Abort
    ${EndIf}
    ${IfNot} ${FileExists} "$INSTDIR\..\MAX.RES"
        MessageBox MB_ICONEXCLAMATION|MB_OK "$(BrhBadParent)"
        Abort
    ${EndIf}

    StrCpy $CheckDir "$INSTDIR\.."
    Call BrhRunCheck

    ${If} $CheckCode == "1"
    ${OrIf} $CheckCode == "2"
        MessageBox MB_ICONEXCLAMATION|MB_OK "$(BrhMissingFiles)$CheckReport"
    ${ElseIf} $CheckCode != "0"
        MessageBox MB_ICONEXCLAMATION|MB_OK "$(BrhCheckFailed)"
    ${EndIf}
FunctionEnd

; --- Original-files checker

; Runs installer/scripts/check-original-files.ps1 against the manifest embedded
; in the setup. $CheckDir is the original game folder; the result is
; $CheckCode (the checker exit code, or "error"/"timeout" from nsExec) and
; $CheckReport (the compact missing-file report shown in the warning).
Function BrhRunCheck
    InitPluginsDir
    SetOutPath "$PLUGINSDIR"
    File "${__FILEDIR__}\scripts\check-original-files.ps1"
    File "${__FILEDIR__}\original-files-manifest.json"

    nsExec::ExecToStack /TIMEOUT=60000 '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$PLUGINSDIR\check-original-files.ps1" -OriginalDir "$CheckDir" -Manifest "$PLUGINSDIR\original-files-manifest.json" -Compact'
    Pop $CheckCode
    Pop $CheckReport
FunctionEnd

; --- Finish page launch

; The client resolves its catalog from the working folder, so the launch runs
; with the install folder as the current directory (SetOutPath changes it).
Function BrhRunGame
    SetOutPath "$INSTDIR"
    Exec '"$INSTDIR\game.exe" ${LAUNCH_ARGS}'
FunctionEnd
