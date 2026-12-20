// Native album IDs, opening on Blue Hour as in the Rune welcome screen.
export const opening = [1, 2, 3, 4, 5, 6, 7, 0]

export function rank(queue: number[], votes: { track: number }[]) {
  const counts = new Map<number, number>()
  for (const { track } of votes) counts.set(track, (counts.get(track) ?? 0) + 1)
  // Stable sort breaks ties in queue order. The currently playing track can't win.
  return queue.slice(1)
    .map(track => ({ track, count: counts.get(track) ?? 0 }))
    .sort((a, b) => b.count - a.count)
}

export function advance(queue: number[], winner: number) {
  const [current, ...rest] = queue
  return [winner, ...rest.filter(id => id !== winner), current]
}
