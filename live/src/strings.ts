const it = {
  invite: 'Invita amici', copy: 'Copia invito', copied: 'Link copiato', link: 'Link di invito',
  heading: 'Vota il prossimo brano', host: 'Il più votato parte per primo. Tocca di nuovo per ritirare il voto.',
  guest: 'La musica suona sul dispositivo di chi ospita. Puoi cambiare voto fino al prossimo brano.',
  vote: 'Vota', votes: 'Voti', play: 'Riproduci', pause: 'Pausa', restart: 'Ricomincia',
  next: 'Prossimo brano', seek: 'Posizione', connecting: 'Connessione alla stanza…',
  unavailable: 'Stanza scaduta o invito non valido.', home: 'Apri Girabrani',
  error: 'Operazione non riuscita. Riprova.', offline: 'Riconnessione in corso…',
  audio: 'Premi Play per riprovare.', setup: 'Per aprire la stanza serve una connessione a Convex.',
}
const en: typeof it = {
  invite: 'Invite friends', copy: 'Copy invite', copied: 'Link copied', link: 'Invite link',
  heading: 'Vote for the next track', host: 'The track with the most votes plays next. Tap again to undo your vote.',
  guest: 'Audio plays on the host’s device. Change your vote until the next track starts.',
  vote: 'Vote for', votes: 'Votes', play: 'Play', pause: 'Pause', restart: 'Restart',
  next: 'Next track', seek: 'Playback position', connecting: 'Connecting to room…',
  unavailable: 'This room expired or the invite is invalid.', home: 'Open Girabrani',
  error: 'Couldn’t save that change. Please retry.', offline: 'Reconnecting…',
  audio: 'Press Play to retry.', setup: 'Connect to Convex to open a room.',
}

const italian = navigator.language.startsWith('it')
document.documentElement.lang = italian ? 'it' : 'en'
export const t = italian ? it : en
