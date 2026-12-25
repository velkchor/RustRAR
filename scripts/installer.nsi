; RustRAR Windows Installer (per-user NSIS script — no UAC required)
Unicode True
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"

!ifndef APP_VERSION
  !define APP_VERSION "0.4.2"
!endif
!ifndef BIN_DIR
  !define BIN_DIR "..\target\release"
!endif
!ifndef ARCH_LABEL
  !define ARCH_LABEL "x64"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "..\target\release\RustRAR-v${APP_VERSION}-windows-${ARCH_LABEL}-setup.exe"
!endif

!define APP_NAME "RustRAR"
!define APP_PUBLISHER "RustRAR"
!define APP_EXE "rustyrar-desktop.exe"
!define UNINSTALL_REG "Software\Microsoft\Windows\CurrentVersion\Uninstall\RustRAR"

Name "${APP_NAME} ${APP_VERSION}"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\Programs\RustRAR"
InstallDirRegKey HKCU "${UNINSTALL_REG}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define MUI_ICON "..\crates\rustyrar-desktop\icons\icon.ico"
!define MUI_UNICON "..\crates\rustyrar-desktop\icons\icon.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Launch ${APP_NAME}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Turkish"
!insertmacro MUI_LANGUAGE "German"
!insertmacro MUI_LANGUAGE "French"
!insertmacro MUI_LANGUAGE "Spanish"
!insertmacro MUI_LANGUAGE "Italian"
!insertmacro MUI_LANGUAGE "Portuguese"
!insertmacro MUI_LANGUAGE "PortugueseBR"
!insertmacro MUI_LANGUAGE "Russian"
!insertmacro MUI_LANGUAGE "Ukrainian"
!insertmacro MUI_LANGUAGE "Polish"
!insertmacro MUI_LANGUAGE "Dutch"
!insertmacro MUI_LANGUAGE "Swedish"
!insertmacro MUI_LANGUAGE "Norwegian"
!insertmacro MUI_LANGUAGE "Danish"
!insertmacro MUI_LANGUAGE "Finnish"
!insertmacro MUI_LANGUAGE "Czech"
!insertmacro MUI_LANGUAGE "Hungarian"
!insertmacro MUI_LANGUAGE "Romanian"
!insertmacro MUI_LANGUAGE "Greek"
!insertmacro MUI_LANGUAGE "Arabic"
!insertmacro MUI_LANGUAGE "Farsi"
!insertmacro MUI_LANGUAGE "Hebrew"
!insertmacro MUI_LANGUAGE "Hindi"
!insertmacro MUI_LANGUAGE "Indonesian"
!insertmacro MUI_LANGUAGE "Vietnamese"
!insertmacro MUI_LANGUAGE "Thai"
!insertmacro MUI_LANGUAGE "Japanese"
!insertmacro MUI_LANGUAGE "Korean"
!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "TradChinese"

Section "!${APP_NAME} (Core Application)" SecCore
  SectionIn RO

  ; Ensure any previous running instance is closed cleanly before overwriting binaries
  nsExec::ExecToLog 'taskkill /F /IM "${APP_EXE}"'

  SetOutPath "$INSTDIR"
  File "${BIN_DIR}\rustyrar-desktop.exe"
  File "${BIN_DIR}\rustyrar.exe"
  File "..\README.md"

  SetOutPath "$INSTDIR\scripts"
  File "install-context-menu.ps1"
  File "uninstall-context-menu.ps1"

  ; Start Menu shortcuts
  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  CreateShortCut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
  CreateShortCut "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk" "$INSTDIR\Uninstall.exe"

  ; Notify Windows Shell so taskbar, Start Menu, and Desktop icons refresh immediately
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  nsExec::ExecToLog 'ie4uinit.exe -show'

  ; Uninstaller + Add/Remove Programs (HKCU)
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "${UNINSTALL_REG}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINSTALL_REG}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${UNINSTALL_REG}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL_REG}" "DisplayIcon" "$INSTDIR\${APP_EXE},0"
  WriteRegStr HKCU "${UNINSTALL_REG}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_REG}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTALL_REG}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_REG}" "NoRepair" 1

  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTALL_REG}" "EstimatedSize" "$0"
SectionEnd

Section "Desktop Shortcut" SecDesktop
  CreateShortCut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
SectionEnd

Section "Windows Explorer Context Menu & Default App" SecContext
  nsExec::ExecToLog 'powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$INSTDIR\scripts\install-context-menu.ps1" -ExecutablePath "$INSTDIR\${APP_EXE}" -RegisterAssociations'
SectionEnd

LangString DESC_SecCore ${LANG_ENGLISH} "Installs RustRAR Desktop and CLI to your user Programs folder and adds RustRAR to the Start Menu."
LangString DESC_SecDesktop ${LANG_ENGLISH} "Creates a Desktop shortcut for quick access."
LangString DESC_SecContext ${LANG_ENGLISH} "Adds 'Compress with RustRAR', 'Extract Here', and 'Extract to Folder' to Windows Explorer right-click menus."

LangString DESC_SecCore ${LANG_TURKISH} "RustRAR Masaüstü ve CLI uygulamasını kullanıcı Programlar klasörüne kurar ve Başlat Menüsüne ekler."
LangString DESC_SecDesktop ${LANG_TURKISH} "Hızlı erişim için Masaüstü kısayolu oluşturur."
LangString DESC_SecContext ${LANG_TURKISH} "Windows Gezgini sağ tık menülerine 'RustRAR ile Sıkıştır', 'Buraya Çıkar' ve 'Klasöre Çıkar' seçeneklerini ekler."

LangString DESC_SecCore ${LANG_GERMAN} "Installiert RustRAR Desktop und CLI im Benutzer-Programmordner und fügt Startmenü-Verknüpfungen hinzu."
LangString DESC_SecDesktop ${LANG_GERMAN} "Erstellt eine Desktop-Verknüpfung für schnellen Zugriff."
LangString DESC_SecContext ${LANG_GERMAN} "Fügt RustRAR-Einträge zum Windows-Explorer-Kontextmenü hinzu."

LangString DESC_SecCore ${LANG_FRENCH} "Installe RustRAR Desktop et CLI dans votre dossier Programmes et l'ajoute au menu Démarrer."
LangString DESC_SecDesktop ${LANG_FRENCH} "Crée un raccourci sur le Bureau pour un accès rapide."
LangString DESC_SecContext ${LANG_FRENCH} "Ajoute les options RustRAR au menu contextuel de l'Explorateur Windows."

LangString DESC_SecCore ${LANG_SPANISH} "Instala RustRAR Desktop y CLI en tu carpeta de Programas y añade accesos en el menú Inicio."
LangString DESC_SecDesktop ${LANG_SPANISH} "Crea un acceso directo en el Escritorio para acceso rápido."
LangString DESC_SecContext ${LANG_SPANISH} "Añade las opciones de RustRAR al menú contextual del Explorador de Windows."

LangString DESC_SecCore ${LANG_RUSSIAN} "Устанавливает RustRAR Desktop и CLI в папку программ пользователя и добавляет ярлыки в меню Пуск."
LangString DESC_SecDesktop ${LANG_RUSSIAN} "Создаёт ярлык на рабочем столе для быстрого доступа."
LangString DESC_SecContext ${LANG_RUSSIAN} "Добавляет пункты RustRAR в контекстное меню Проводника Windows."

LangString DESC_SecCore ${LANG_JAPANESE} "RustRAR デスクトップと CLI をユーザーフォルダにインストールし、スタートメニューに追加します。"
LangString DESC_SecDesktop ${LANG_JAPANESE} "すばやく起動できるデスクトップショートカットを作成します。"
LangString DESC_SecContext ${LANG_JAPANESE} "Windows エクスプローラーの右クリックメニューに RustRAR を追加します。"

LangString DESC_SecCore ${LANG_SIMPCHINESE} "将 RustRAR 桌面版和命令行工具安装到用户程序文件夹并添加到开始菜单。"
LangString DESC_SecDesktop ${LANG_SIMPCHINESE} "创建桌面快捷方式以便快速访问。"
LangString DESC_SecContext ${LANG_SIMPCHINESE} "在 Windows 资源管理器右键菜单中添加 RustRAR 选项。"

LangString DESC_SecCore ${LANG_TRADCHINESE} "將 RustRAR 桌面版與命令列工具安裝至使用者程式資料夾並新增至開始功能表。"
LangString DESC_SecDesktop ${LANG_TRADCHINESE} "建立桌面捷徑以便快速存取。"
LangString DESC_SecContext ${LANG_TRADCHINESE} "將 RustRAR 選項新增至 Windows 檔案總管右鍵選單。"

LangString DESC_SecCore ${LANG_ITALIAN} "Installa RustRAR Desktop e CLI nella cartella Programmi utente e nel menu Start."
LangString DESC_SecDesktop ${LANG_ITALIAN} "Crea un collegamento sul Desktop per un accesso rapido."
LangString DESC_SecContext ${LANG_ITALIAN} "Aggiunge le voci RustRAR al menu contestuale di Esplora file."

LangString DESC_SecCore ${LANG_PORTUGUESE} "Instala o RustRAR Desktop e CLI na pasta Programas do utilizador e no menu Iniciar."
LangString DESC_SecDesktop ${LANG_PORTUGUESE} "Cria um atalho no Ambiente de Trabalho para acesso rápido."
LangString DESC_SecContext ${LANG_PORTUGUESE} "Adiciona opções RustRAR ao menu de contexto do Explorador do Windows."

LangString DESC_SecCore ${LANG_PORTUGUESEBR} "Instala o RustRAR Desktop e CLI na pasta Programas do usuário e no menu Iniciar."
LangString DESC_SecDesktop ${LANG_PORTUGUESEBR} "Cria um atalho na Área de Trabalho para acesso rápido."
LangString DESC_SecContext ${LANG_PORTUGUESEBR} "Adiciona opções RustRAR ao menu de contexto do Windows Explorer."

LangString DESC_SecCore ${LANG_UKRAINIAN} "Встановлює RustRAR Desktop і CLI у папку програм користувача та меню Пуск."
LangString DESC_SecDesktop ${LANG_UKRAINIAN} "Створює ярлик на робочому столі для швидкого доступу."
LangString DESC_SecContext ${LANG_UKRAINIAN} "Додає пункти RustRAR до контекстного меню Провідника Windows."

LangString DESC_SecCore ${LANG_POLISH} "Instaluje RustRAR Desktop i CLI w folderze programów użytkownika oraz menu Start."
LangString DESC_SecDesktop ${LANG_POLISH} "Tworzy skrót na pulpicie dla szybkiego dostępu."
LangString DESC_SecContext ${LANG_POLISH} "Dodaje opcje RustRAR do menu kontekstowego Eksploratora Windows."

LangString DESC_SecCore ${LANG_DUTCH} "Installeert RustRAR Desktop en CLI in uw gebruikersmap Programma's en het startmenu."
LangString DESC_SecDesktop ${LANG_DUTCH} "Maakt een bureaubladsnelkoppeling voor snelle toegang."
LangString DESC_SecContext ${LANG_DUTCH} "Voegt RustRAR-opties toe aan het contextmenu van Windows Verkenner."

LangString DESC_SecCore ${LANG_SWEDISH} "Installerar RustRAR Desktop och CLI i din användarmapp och Start-menyn."
LangString DESC_SecDesktop ${LANG_SWEDISH} "Skapar en skrivbordsgenväg för snabb åtkomst."
LangString DESC_SecContext ${LANG_SWEDISH} "Lägger till RustRAR i högerklicksmenyn i Utforskaren i Windows."

LangString DESC_SecCore ${LANG_NORWEGIAN} "Installerer RustRAR Desktop og CLI i brukerens programmappe og Start-menyen."
LangString DESC_SecDesktop ${LANG_NORWEGIAN} "Oppretter en skrivebordssnarvei for rask tilgang."
LangString DESC_SecContext ${LANG_NORWEGIAN} "Legger til RustRAR i høyreklikkmenyen i Windows Utforsker."

LangString DESC_SecCore ${LANG_DANISH} "Installerer RustRAR Desktop og CLI i brugerens programmappe og Start-menuen."
LangString DESC_SecDesktop ${LANG_DANISH} "Opretter en skrivebordsgenvej til hurtig adgang."
LangString DESC_SecContext ${LANG_DANISH} "Tilføjer RustRAR til højrekliksmenuen i Windows Stifinder."

LangString DESC_SecCore ${LANG_FINNISH} "Asentaa RustRAR Desktopin ja CLI:n käyttäjän ohjelmakansioon ja Käynnistä-valikkoon."
LangString DESC_SecDesktop ${LANG_FINNISH} "Luo työpöytäpikakuvakkeen nopeaa käyttöä varten."
LangString DESC_SecContext ${LANG_FINNISH} "Lisää RustRAR-valinnat Windowsin Resurssienhallinnan pikavalikkoon."

LangString DESC_SecCore ${LANG_CZECH} "Nainstaluje RustRAR Desktop a CLI do uživatelské složky programů a nabídky Start."
LangString DESC_SecDesktop ${LANG_CZECH} "Vytvoří zástupce na ploše pro rychlý přístup."
LangString DESC_SecContext ${LANG_CZECH} "Přidá položky RustRAR do kontextové nabídky Průzkumníka Windows."

LangString DESC_SecCore ${LANG_HUNGARIAN} "Telepíti a RustRAR Desktop és CLI alkalmazást a felhasználói mappába és a Start menübe."
LangString DESC_SecDesktop ${LANG_HUNGARIAN} "Asztali parancsikont hoz létre a gyors eléréshez."
LangString DESC_SecContext ${LANG_HUNGARIAN} "Hozzáadja a RustRAR menüpontokat a Windows Intéző helyi menüjéhez."

LangString DESC_SecCore ${LANG_ROMANIAN} "Instalează RustRAR Desktop și CLI în folderul de programe al utilizatorului și meniul Start."
LangString DESC_SecDesktop ${LANG_ROMANIAN} "Creează o scurtătură pe Desktop pentru acces rapid."
LangString DESC_SecContext ${LANG_ROMANIAN} "Adaugă opțiunile RustRAR în meniul contextual Windows Explorer."

LangString DESC_SecCore ${LANG_GREEK} "Εγκαθιστά το RustRAR Desktop και CLI στον φάκελο προγραμμάτων χρήστη και στο μενού Έναρξη."
LangString DESC_SecDesktop ${LANG_GREEK} "Δημιουργεί συντόμευση στην επιφάνεια εργασίας."
LangString DESC_SecContext ${LANG_GREEK} "Προσθέτει επιλογές RustRAR στο μενού δεξιού κλικ του Windows Explorer."

LangString DESC_SecCore ${LANG_ARABIC} "يثبّت RustRAR Desktop و CLI في مجلد برامج المستخدم وقائمة ابدأ."
LangString DESC_SecDesktop ${LANG_ARABIC} "ينشئ اختصارًا على سطح المكتب للوصول السريع."
LangString DESC_SecContext ${LANG_ARABIC} "يضيف خيارات RustRAR إلى قائمة النقر بزر الفأرة الأيمن في Windows Explorer."

LangString DESC_SecCore ${LANG_FARSI} "برنامه RustRAR Desktop و CLI را در پوشه برنامه‌های کاربر و منوی استارت نصب می‌کند."
LangString DESC_SecDesktop ${LANG_FARSI} "میان‌بری روی دسکتاپ برای دسترسی سریع می‌سازد."
LangString DESC_SecContext ${LANG_FARSI} "گزینه‌های RustRAR را به منوی کلیک راست Windows Explorer اضافه می‌کند."

LangString DESC_SecCore ${LANG_HEBREW} "מתקין את RustRAR Desktop ו-CLI בתיקיית התוכניות של המשתמש ובתפריט התחל."
LangString DESC_SecDesktop ${LANG_HEBREW} "יוצר קיצור דרך בשולחן העבודה לגישה מהירה."
LangString DESC_SecContext ${LANG_HEBREW} "מוסיף אפשרויות RustRAR לתפריט ההקשר של סייר Windows."

LangString DESC_SecCore ${LANG_HINDI} "RustRAR Desktop और CLI को उपयोगकर्ता के Programs फ़ोल्डर और Start Menu में इंस्टॉल करता है।"
LangString DESC_SecDesktop ${LANG_HINDI} "त्वरित पहुँच के लिए डेस्कटॉप शॉर्टकट बनाता है।"
LangString DESC_SecContext ${LANG_HINDI} "Windows Explorer के राइट-क्लिक मेनू में RustRAR विकल्प जोड़ता है।"

LangString DESC_SecCore ${LANG_INDONESIAN} "Memasang RustRAR Desktop dan CLI ke folder Programs pengguna dan Start Menu."
LangString DESC_SecDesktop ${LANG_INDONESIAN} "Membuat pintasan Desktop untuk akses cepat."
LangString DESC_SecContext ${LANG_INDONESIAN} "Menambahkan opsi RustRAR ke menu klik kanan Windows Explorer."

LangString DESC_SecCore ${LANG_VIETNAMESE} "Cài đặt RustRAR Desktop và CLI vào thư mục Programs của người dùng và Start Menu."
LangString DESC_SecDesktop ${LANG_VIETNAMESE} "Tạo lối tắt trên màn hình nền để truy cập nhanh."
LangString DESC_SecContext ${LANG_VIETNAMESE} "Thêm các tùy chọn RustRAR vào menu chuột phải Windows Explorer."

LangString DESC_SecCore ${LANG_THAI} "ติดตั้ง RustRAR Desktop และ CLI ลงในโฟลเดอร์ Programs ของผู้ใช้และ Start Menu"
LangString DESC_SecDesktop ${LANG_THAI} "สร้างทางลัดบนเดสก์ท็อปเพื่อเข้าถึงได้รวดเร็ว"
LangString DESC_SecContext ${LANG_THAI} "เพิ่มตัวเลือก RustRAR ในเมนูคลิกขวาของ Windows Explorer"

LangString DESC_SecCore ${LANG_KOREAN} "사용자 Programs 폴더와 시작 메뉴에 RustRAR Desktop 및 CLI를 설치합니다."
LangString DESC_SecDesktop ${LANG_KOREAN} "빠른 실행을 위해 바탕 화면 바로 가기를 만듭니다."
LangString DESC_SecContext ${LANG_KOREAN} "Windows 탐색기 우클릭 메뉴에 RustRAR 항목을 추가합니다."

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecCore} $(DESC_SecCore)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} $(DESC_SecDesktop)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecContext} $(DESC_SecContext)
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  nsExec::ExecToLog 'taskkill /F /IM "${APP_EXE}"'
  nsExec::ExecToLog 'powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$INSTDIR\scripts\uninstall-context-menu.ps1"'

  Delete "$DESKTOP\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"

  Delete "$INSTDIR\rustyrar-desktop.exe"
  Delete "$INSTDIR\rustyrar.exe"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\Uninstall.exe"
  Delete "$INSTDIR\scripts\install-context-menu.ps1"
  Delete "$INSTDIR\scripts\uninstall-context-menu.ps1"
  RMDir "$INSTDIR\scripts"
  RMDir "$INSTDIR"

  DeleteRegKey HKCU "${UNINSTALL_REG}"
SectionEnd
