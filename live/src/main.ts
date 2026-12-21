import { ConvexClient } from 'convex/browser'
import type { FunctionReturnType } from 'convex/server'
import { api } from '../convex/_generated/api'
import type { Id } from '../convex/_generated/dataModel'
import { advance, opening, rank } from '../queue'
import album from './album.json'
import { t } from './strings'

const find = <T extends HTMLElement = HTMLElement>(selector: string) => document.querySelector<T>(selector)!
const main = find('main')
const audio = find<HTMLAudioElement>('audio')
const invite = find<HTMLButtonElement>('#invite')
const link = find<HTMLInputElement>('#link')
const seek = find<HTMLInputElement>('#seek')
const play = find<HTMLButtonElement>('#play')
const restart = find<HTMLButtonElement>('#restart')
const status = find('#status')
const wave = find('#wave')
const list = find('ol')
const retry = find<HTMLAnchorElement>('#retry')
const address = new URL(location.href)
const endpoint = import.meta.env.VITE_CONVEX_URL
const client = endpoint ? new ConvexClient(endpoint) : null
const voter = localStorage.girabraniVoter ??= crypto.randomUUID()
let room = (address.searchParams.get('room') ?? address.searchParams.get('host')) as Id<'rooms'> | null
const savedHost = room && localStorage.getItem('host:' + room)
const guest = address.searchParams.has('room') || (room !== null && !savedHost)
const host = savedHost || crypto.randomUUID()
let queue = opening
let current = -1
let round = 0
let playRequested = false
let loading: AbortController | undefined
let advancing = false
let voting = false
let creating: Promise<Id<'rooms'>> | undefined

find('#heading').textContent = t.heading
find('#hint').textContent = guest ? t.guest : t.host
find('#controls').hidden = guest
restart.ariaLabel = t.restart
find('#next').ariaLabel = t.next
seek.ariaLabel = t.seek
link.ariaLabel = t.link
retry.href = './'
retry.textContent = t.home

function clock(seconds: number) {
  return '0:' + Math.floor(seconds).toString().padStart(2, '0')
}

function position(seconds: number) {
  seek.value = String(seconds)
  find('#time').textContent = clock(seconds)
  wave.style.setProperty('--played', seconds / Number(seek.max) * 100 + '%')
}

function playback() {
  const playing = loading ? playRequested : !audio.paused
  play.ariaLabel = playing ? t.pause : t.play
  play.classList.toggle('playing', playing)
}

async function start() {
  status.textContent = ''
  playRequested = true
  if (!audio.hasAttribute('src')) {
    if (!loading) void loadAudio(current)
    playback()
    return
  }
  const source = audio.src
  try {
    await audio.play()
  } catch {
    if (source === audio.src && playRequested) {
      playRequested = false
      status.textContent = t.audio
      playback()
    }
  }
}

// Convex static hosting returns whole MP3s even for byte-range requests.
// A local blob lets the browser seek within each short demo track.
async function loadAudio(id: number) {
  loading?.abort()
  const request = new AbortController()
  loading = request
  seek.disabled = restart.disabled = true
  if (audio.hasAttribute('src')) {
    URL.revokeObjectURL(audio.src)
    audio.removeAttribute('src')
    audio.load()
  }
  try {
    const response = await fetch(`./album/${id}.mp3`, { signal: request.signal })
    if (!response.ok) throw Error(t.audio)
    const data = await response.blob()
    if (request.signal.aborted) return
    audio.src = URL.createObjectURL(data)
    seek.disabled = restart.disabled = false
    if (playRequested) void start()
  } catch {
    if (!request.signal.aborted) {
      playRequested = false
      status.textContent = t.audio
    }
  } finally {
    if (loading === request) {
      loading = undefined
      playback()
    }
  }
}

function track(id: number) {
  if (current === id) return
  current = id
  const song = album[id]
  const cover = new URL(`./album/${id}.png`, location.href).href
  find<HTMLImageElement>('#cover').src = cover
  document.body.style.setProperty('--cover', `url("${cover}")`)
  find('#title').textContent = song.title
  find('#artist').textContent = song.artist
  document.title = song.title + ' · Girabrani'
  if (guest) return

  void loadAudio(id)
  seek.max = String(song.duration)
  position(0)
  find('#length').textContent = clock(song.duration)
  wave.replaceChildren(...song.peaks.map(peak => {
    const bar = document.createElement('i')
    bar.style.height = Math.max(8, peak) + '%'
    return bar
  }))
  playback()
}

type View = FunctionReturnType<typeof api.rooms.view>

function render(view: View) {
  if (!view) {
    playRequested = false
    loading?.abort()
    audio.pause()
    main.hidden = invite.hidden = link.hidden = true
    status.textContent = t.unavailable
    retry.hidden = false
    return
  }
  main.hidden = false
  invite.hidden = guest
  invite.textContent = room ? t.copy : t.invite
  round = view.round
  track(view.current)
  const focused = document.activeElement?.closest('li')?.dataset.id
  const rows = view.next.map(({ track: id, count }) => {
    const song = album[id]
    const item = document.createElement('li')
    item.dataset.id = String(id)
    const button = document.createElement('button')
    button.innerHTML = '<img alt=""><span><strong></strong><small></small></span><b></b>'
    button.querySelector('img')!.src = `./album/${id}.png`
    button.querySelector('strong')!.textContent = song.title
    button.querySelector('small')!.textContent = song.artist
    button.querySelector('b')!.textContent = String(count)
    button.ariaLabel = `${t.vote} ${song.title}. ${t.votes} ${count}`
    button.setAttribute('aria-pressed', String(view.selection === id))
    button.onclick = () => vote(view.selection === id ? null : id)
    item.append(button)
    return item
  })
  list.replaceChildren(...rows)
  if (focused) (rows.find(row => row.dataset.id === focused) ?? rows[0])
    .querySelector('button')!.focus({ preventScroll: true })
}

function watch(id: Id<'rooms'>) {
  client!.onUpdate(api.rooms.view, { room: id, voter }, view => {
    if (status.textContent === t.connecting) status.textContent = ''
    render(view)
  }, () => render(null))
}

// Start a shared room only when the host invites someone or casts a vote.
async function ensureRoom() {
  if (room) return room
  if (!client) throw Error(t.setup)
  if (!creating) {
    creating = client.mutation(api.rooms.create, { host, queue }).then(id => {
      room = id
      localStorage.setItem('host:' + id, host)
      history.replaceState(null, '', '?host=' + id)
      watch(id)
      return id
    }).finally(() => { creating = undefined })
  }
  return creating
}

async function vote(id: number | null) {
  if (voting || advancing) return
  voting = true
  const ballotRound = round
  status.textContent = ''
  try {
    const idRoom = await ensureRoom()
    await client!.mutation(api.rooms.vote, { room: idRoom, voter, round: ballotRound, track: id })
  } catch {
    status.textContent = client ? t.error : t.setup
  } finally {
    voting = false
  }
}

async function next() {
  if (advancing) return
  advancing = true
  if (!loading) playRequested = audio.ended || !audio.paused
  try {
    if (creating) await creating
    if (room) {
      await client!.mutation(api.rooms.next, { room, host, round })
    } else {
      queue = advance(queue, queue[1])
      preview()
    }
  } catch {
    if (!loading) playRequested = !audio.paused
    status.textContent = t.error
  } finally {
    advancing = false
  }
}

invite.onclick = async () => {
  invite.disabled = true
  try {
    const id = await ensureRoom()
    link.value = new URL('?room=' + id, location.href).href
    try {
      await navigator.clipboard.writeText(link.value)
      link.hidden = true
      status.textContent = t.copied
      setTimeout(() => {
        if (status.textContent === t.copied) status.textContent = ''
      }, 2500)
    } catch {
      link.hidden = false
      link.select()
    }
  } catch {
    status.textContent = client ? t.error : t.setup
  } finally {
    invite.disabled = false
  }
}

play.onclick = () => {
  if (loading ? !playRequested : audio.paused) return start()
  playRequested = false
  audio.pause()
  playback()
}
restart.onclick = () => { audio.currentTime = 0 }
find('#next').onclick = next
seek.oninput = () => { audio.currentTime = Number(seek.value) }
audio.ontimeupdate = () => position(audio.currentTime)
audio.onplay = audio.onpause = playback
audio.onended = next

function preview() {
  render({ current: queue[0], round: 0, next: rank(queue, []), selection: null })
}

if (room && client) {
  status.textContent = t.connecting
  watch(room)
} else if (room !== null) {
  render(null)
} else {
  preview()
}

client?.subscribeToConnectionState(state => {
  if (!state.isWebSocketConnected && state.hasEverConnected) status.textContent = t.offline
  if (state.isWebSocketConnected && status.textContent === t.offline) status.textContent = ''
})
