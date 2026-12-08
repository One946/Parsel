// The settings window's texts, in Italian and English (#15). The tray's are
// on the Rust side (src-tauri/src/i18n.rs).

import type { Lang } from './bindings'

const it = {
  sections: {
    dictation: 'Dettatura',
    insertion: 'Inserimento',
    model: 'Modello',
    general: 'Generale',
  },

  backup: (path: string) =>
    `Il file delle impostazioni non era leggibile: è stato spostato in ${path} e Parsel è ripartito dai valori predefiniti.`,
  saveError: (e: string) =>
    `Impossibile salvare le impostazioni (${e}). Restano attive fino alla chiusura di Parsel.`,
  ok: 'Ok',

  hotkey: 'Hotkey',
  hotkeyHint: 'Clicca e premi il tasto da usare per dettare.',
  hotkeyCapturing: 'Premi un tasto… (Esc per annullare)',
  hotkeyReset: 'Ripristina default',
  hotkeyCharacter: (c: string) => `Nel tuo layout scrive «${c}»`,
  hotkeyLosesCharacter: 'Questo tasto non scriverà più il suo carattere.',
  hotkeyOccupied: (old: string) => `Questo tasto è già usato da un'altra app. Resta ${old}.`,
  hotkeyInvalid: (old: string) => `Questo tasto non si può usare. Resta ${old}.`,
  hotkeyNotRegistered: "L'hotkey è usato da un'altra app e non funziona: scegline un altro.",

  mode: 'Modalità',
  modes: {
    hybrid: ['Ibrido', 'Tocca per avviare e fermare, oppure tieni premuto e rilascia.'],
    'push-to-talk': ['Push-to-talk', 'Detta finché tieni premuto il tasto.'],
    toggle: ['Toggle', 'Una pressione avvia, la successiva ferma.'],
  },

  language: 'Lingua di trascrizione',
  languageAuto: 'Automatica',
  languageNote: 'Per testi misti italiano/inglese, fissare Italiano dà risultati più stabili.',
  spoken: 'Lingue che parli',
  spokenChoose: 'Scegli una lingua…',
  spokenAdd: 'Aggiungi',
  spokenRemove: (name: string) => `Togli ${name}`,
  spokenHint: "Se il modello rileva un'altra lingua, Parsel trascrive di nuovo in una di queste.",

  vocabulary: 'Vocabolario',
  vocabularyHint: 'Termini tecnici e nomi propri che il modello deve riconoscere.',
  vocabularyPlaceholder: 'Es.: Tauri, Svelte, Kubernetes, pull request, Claude Code',
  vocabularyTokens: (n: number, max: number) => `~${n} / ${max} token`,
  vocabularyTooLong: (max: number) => `Oltre ~${max} token il testo viene troncato.`,

  microphone: 'Microfono',
  microphoneSystem: 'Predefinito di sistema',
  microphoneMissingOption: (name: string) => `${name} (non collegato)`,
  microphoneMissing:
    'Il microfono scelto non è collegato: si usa quello predefinito di sistema.',

  sound: 'Suono',
  soundLabel: "Segnale acustico all'avvio e in caso di errore",

  insertMode: 'Modalità di Inserimento',
  insertModes: {
    paste: ['Incolla', 'Incolla il testo e poi ripristina gli appunti.'],
    type: ['Digita', 'Digita il testo carattere per carattere, senza toccare gli appunti.'],
    'clipboard-only': ['Solo appunti', 'Copia il testo negli appunti: lo incolli tu.'],
  },
  pasteShortcut: 'Combinazione di incolla',
  autoEnter: 'Invio automatico',
  autoEnterLabel: "Premi Invio dopo l'Inserimento",

  welcomeTitle: 'Benvenuto in Parsel',
  welcomeHint: (key: string) =>
    `Tieni premuto ${key} per dettare, oppure toccalo per avviare e fermare.`,
  welcomeDownload: (name: string, size: string) => `Scarica ${name} (${size})`,
  done: 'Fatto',
  autostart: 'Avvio al login',
  autostartLabel: 'Avvia Parsel al login',
  cpuOnly: (name: string) =>
    `Nessuna GPU trovata: è preselezionato ${name}, più rapido sul processore.`,
  models: 'Modelli',
  activeModel: 'Attivo',
  modelStates: {
    missing: 'Non scaricato',
    partial: (p: number) => `Download interrotto al ${p}%`,
    downloading: (p: number) => `Download: ${p}%`,
    verifying: 'Verifica del file…',
    ready: 'Scaricato',
    corrupt: 'File danneggiato o non corrispondente',
    failed: 'Download non riuscito',
  },
  modelActions: {
    download: 'Scarica',
    resume: 'Riprendi',
    retry: 'Riprova',
    redownload: 'Riscarica',
    cancel: 'Annulla',
    use: 'Usa',
    delete: 'Elimina',
  },
  deleteActive: 'Per eliminare il modello attivo, passa prima a un altro.',
  switchesWhenDone: 'Al termine del download diventa il modello attivo.',
  failures: {
    noSpace: (needed: string, available: string) =>
      `Spazio su disco insufficiente: servono ${needed}, liberi ${available}.`,
    network: (m: string) => `Rete non disponibile o download interrotto (${m}).`,
    hash: 'Il file scaricato non corrisponde al catalogo (SHA-256), anche al secondo tentativo.',
    disk: (m: string) => `Errore del disco: ${m}`,
  },
  manualDownload: (file: string) =>
    `Senza rete puoi scaricare ${file} a mano e metterlo nella cartella dei modelli: Parsel lo riconosce se il file corrisponde.`,
  backend: 'Backend',
  backendStarting: 'Avvio del Motore…',
  cudaHint: 'Installa CUDA 12.x per circa 2× di velocità su NVIDIA.',
  unloadAfter: 'Libera la VRAM dopo',
  unloadOptions: { never: 'Mai', '5m': '5 minuti', '15m': '15 minuti', '1h': '1 ora' },
  unloadHint:
    'Dopo questo tempo senza dettature il modello lascia la memoria; alla dettatura successiva si ricarica.',
  modelsFolder: 'Cartella dei modelli',
  openFolder: 'Apri cartella',

  uiLanguage: "Lingua dell'interfaccia",
  uiLanguages: { system: 'Segue il sistema', it: 'Italiano', en: 'English' },
  logs: 'Log',
  openLogs: 'Apri log',
  reset: 'Ripristina impostazioni',
  resetConfirm:
    'Riportare tutte le impostazioni ai valori predefiniti? Il modello attivo e i modelli scaricati non cambiano.',
  resetDo: 'Ripristina',
  cancel: 'Annulla',
  version: (v: string) => `Parsel ${v}`,
  repo: 'Codice sorgente',

  keys: {
    Pause: 'Pausa',
    CapsLock: 'Bloc Maiusc',
    Space: 'Spazio',
    Enter: 'Invio',
    Backspace: 'Backspace',
    Tab: 'Tab',
    Insert: 'Ins',
    Delete: 'Canc',
    Home: 'Home',
    End: 'Fine',
    PageUp: 'Pag ↑',
    PageDown: 'Pag ↓',
    PrintScreen: 'Stamp',
    ScrollLock: 'Bloc Scorr',
    NumLock: 'Bloc Num',
    Control: 'Ctrl',
    Alt: 'Alt',
    Shift: 'Maiusc',
  } as Record<string, string>,
}

type Texts = typeof it

const en: Texts = {
  sections: {
    dictation: 'Dictation',
    insertion: 'Insertion',
    model: 'Model',
    general: 'General',
  },

  backup: (path: string) =>
    `The settings file could not be read: it was moved to ${path} and Parsel started from the defaults.`,
  saveError: (e: string) =>
    `The settings could not be saved (${e}). They apply until Parsel quits.`,
  ok: 'OK',

  hotkey: 'Hotkey',
  hotkeyHint: 'Click and press the key to dictate with.',
  hotkeyCapturing: 'Press a key… (Esc to cancel)',
  hotkeyReset: 'Restore default',
  hotkeyCharacter: (c: string) => `In your layout it types “${c}”`,
  hotkeyLosesCharacter: 'This key will no longer type its character.',
  hotkeyOccupied: (old: string) => `Another app already uses this key. ${old} stays.`,
  hotkeyInvalid: (old: string) => `This key cannot be used. ${old} stays.`,
  hotkeyNotRegistered: 'Another app uses the hotkey, so it does not work: pick another one.',

  mode: 'Mode',
  modes: {
    hybrid: ['Hybrid', 'Tap to start and stop, or hold and release.'],
    'push-to-talk': ['Push-to-talk', 'Dictate while you hold the key.'],
    toggle: ['Toggle', 'One press starts, the next one stops.'],
  },

  language: 'Transcription language',
  languageAuto: 'Automatic',
  languageNote: 'For mixed Italian/English text, setting Italian gives steadier results.',
  spoken: 'Languages you speak',
  spokenChoose: 'Choose a language…',
  spokenAdd: 'Add',
  spokenRemove: (name: string) => `Remove ${name}`,
  spokenHint: 'If the model detects another language, Parsel transcribes again in one of these.',

  vocabulary: 'Vocabulary',
  vocabularyHint: 'Technical terms and names the model should recognize.',
  vocabularyPlaceholder: 'E.g.: Tauri, Svelte, Kubernetes, pull request, Claude Code',
  vocabularyTokens: (n: number, max: number) => `~${n} / ${max} tokens`,
  vocabularyTooLong: (max: number) => `Past ~${max} tokens the text is cut.`,

  microphone: 'Microphone',
  microphoneSystem: 'System default',
  microphoneMissingOption: (name: string) => `${name} (not connected)`,
  microphoneMissing: 'The chosen microphone is not connected: the system default is used.',

  sound: 'Sound',
  soundLabel: 'Beep on start and on errors',

  insertMode: 'Insertion mode',
  insertModes: {
    paste: ['Paste', 'Pastes the text, then restores the clipboard.'],
    type: ['Type', 'Types the text key by key, without touching the clipboard.'],
    'clipboard-only': ['Clipboard only', 'Copies the text to the clipboard for you to paste.'],
  },
  pasteShortcut: 'Paste shortcut',
  autoEnter: 'Auto Enter',
  autoEnterLabel: 'Press Enter after the insertion',

  welcomeTitle: 'Welcome to Parsel',
  welcomeHint: (key: string) => `Hold ${key} to dictate, or tap it to start and stop.`,
  welcomeDownload: (name: string, size: string) => `Download ${name} (${size})`,
  done: 'Done',
  autostart: 'Start at login',
  autostartLabel: 'Start Parsel at login',
  cpuOnly: (name: string) => `No GPU found: ${name} is preselected, as it is faster on the CPU.`,
  models: 'Models',
  activeModel: 'Active',
  modelStates: {
    missing: 'Not downloaded',
    partial: (p: number) => `Download stopped at ${p}%`,
    downloading: (p: number) => `Downloading: ${p}%`,
    verifying: 'Checking the file…',
    ready: 'Downloaded',
    corrupt: 'File damaged or not matching',
    failed: 'Download failed',
  },
  modelActions: {
    download: 'Download',
    resume: 'Resume',
    retry: 'Retry',
    redownload: 'Download again',
    cancel: 'Cancel',
    use: 'Use',
    delete: 'Delete',
  },
  deleteActive: 'To delete the active model, switch to another one first.',
  switchesWhenDone: 'Once downloaded, it becomes the active model.',
  failures: {
    noSpace: (needed: string, available: string) =>
      `Not enough disk space: ${needed} needed, ${available} free.`,
    network: (m: string) => `No network, or the download was interrupted (${m}).`,
    hash: 'The downloaded file does not match the catalog (SHA-256), even on the second try.',
    disk: (m: string) => `Disk error: ${m}`,
  },
  manualDownload: (file: string) =>
    `Without a network you can download ${file} yourself and put it in the models folder: Parsel picks it up if the file matches.`,
  backend: 'Backend',
  backendStarting: 'Starting the engine…',
  cudaHint: 'Install CUDA 12.x for about 2× the speed on NVIDIA.',
  unloadAfter: 'Free the VRAM after',
  unloadOptions: { never: 'Never', '5m': '5 minutes', '15m': '15 minutes', '1h': '1 hour' },
  unloadHint:
    'After this long without dictating, the model leaves memory; the next dictation loads it again.',
  modelsFolder: 'Models folder',
  openFolder: 'Open folder',

  uiLanguage: 'Interface language',
  uiLanguages: { system: 'Follow the system', it: 'Italiano', en: 'English' },
  logs: 'Logs',
  openLogs: 'Open logs',
  reset: 'Reset settings',
  resetConfirm:
    'Put every setting back to its default? The active model and the downloaded models do not change.',
  resetDo: 'Reset',
  cancel: 'Cancel',
  version: (v: string) => `Parsel ${v}`,
  repo: 'Source code',

  keys: {
    Pause: 'Pause',
    CapsLock: 'Caps Lock',
    Space: 'Space',
    Enter: 'Enter',
    Backspace: 'Backspace',
    Tab: 'Tab',
    Insert: 'Insert',
    Delete: 'Delete',
    Home: 'Home',
    End: 'End',
    PageUp: 'Page Up',
    PageDown: 'Page Down',
    PrintScreen: 'Print Screen',
    ScrollLock: 'Scroll Lock',
    NumLock: 'Num Lock',
    Control: 'Ctrl',
    Alt: 'Alt',
    Shift: 'Shift',
  },
}

export function texts(lang: Lang): Texts {
  return lang === 'it' ? it : en
}

export type { Texts }
