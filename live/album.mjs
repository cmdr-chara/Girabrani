import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { createStep, createWorkflow } from '@mastra/core/workflows'
import { z } from 'zod'

const track = z.object({
  id: z.number().int(),
  title: z.string(),
  artist: z.string(),
  duration: z.number().positive(),
  peaks: z.array(z.number()).length(64),
})
const album = z.array(track).length(8)
const scratch = mkdtempSync(join(tmpdir(), 'girabrani-'))

const render = createStep({
  id: 'render-native-studies',
  inputSchema: z.object({}),
  outputSchema: album,
  execute: async () => {
    const output = execFileSync('cargo', [
      'run', '--locked', '-q', '-p', 'girabrani-audio', '--example', 'live_album', '--', scratch,
    ], { cwd: '../rust', encoding: 'utf8' })
    return album.parse(output.trim().split('\n').map(line => {
      const [id, title, artist, milliseconds, peaks] = line.split('\t')
      return { id: Number(id), title, artist, duration: Number(milliseconds) / 1000, peaks: JSON.parse(peaks) }
    }))
  },
})

const encode = createStep({
  id: 'prepare-web-audio',
  inputSchema: track,
  outputSchema: track,
  execute: async ({ inputData: song }) => {
    const slug = song.title.toLowerCase().replaceAll(' ', '-')
    copyFileSync(`../rust/girabrani-ui/assets/${slug}.png`, `public/album/${song.id}.png`)
    execFileSync('ffmpeg', [
      '-loglevel', 'error', '-y', '-i', join(scratch, `${song.id}.wav`),
      '-ac', '1', '-b:a', '128k', `public/album/${song.id}.mp3`,
    ])
    return song
  },
})

const prepare = createWorkflow({
  id: 'girabrani-album',
  inputSchema: render.inputSchema,
  outputSchema: album,
}).then(render).foreach(encode, { concurrency: 2 }).commit()

try {
  mkdirSync('public/album', { recursive: true })
  mkdirSync('src', { recursive: true })
  const run = await prepare.createRun()
  const result = await run.start({ inputData: {} })
  if (result.status !== 'success') throw result.error ?? Error(result.status)
  const tracks = album.parse(result.result).sort((a, b) => a.id - b.id)
  writeFileSync('src/album.json', JSON.stringify(tracks))
  console.log(`Prepared ${tracks.length} tracks with covers and waveforms`)
} finally {
  rmSync(scratch, { force: true, recursive: true })
}
