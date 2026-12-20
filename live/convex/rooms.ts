import { ConvexError, v } from 'convex/values'
import { internal } from './_generated/api'
import { internalMutation, mutation, query } from './_generated/server'
import type { Doc } from './_generated/dataModel'
import { advance, opening, rank } from '../queue'

const lifetime = 6 * 60 * 60 * 1000
const room = v.id('rooms')
const round = v.number()
const voter = v.string()

function checkKey(key: string) {
  if (!/^[0-9a-f-]{36}$/.test(key)) throw new ConvexError('Invalid browser ID')
}

function active(value: Doc<'rooms'> | null): value is Doc<'rooms'> {
  return value !== null && Date.now() < value._creationTime + lifetime
}

export const create = mutation({
  args: { host: v.string(), queue: v.array(v.number()) },
  handler: async (ctx, { host, queue }) => {
    checkKey(host)
    if (queue.length !== opening.length || !opening.every(id => queue.includes(id))) {
      throw new ConvexError('Invalid album')
    }
    const id = await ctx.db.insert('rooms', { host, queue, round: 0, votes: [] })
    await ctx.scheduler.runAfter(lifetime, internal.rooms.expire, { room: id })
    return id
  },
})

export const expire = internalMutation({
  args: { room },
  handler: async (ctx, { room }) => {
    await ctx.db.delete(room)
  },
})

export const view = query({
  args: { room, voter },
  handler: async (ctx, { room, voter }) => {
    const state = await ctx.db.get(room)
    if (!active(state)) return null
    return {
      current: state.queue[0],
      round: state.round,
      next: rank(state.queue, state.votes),
      selection: state.votes.find(v => v.voter === voter)?.track ?? null,
    }
  },
})

export const vote = mutation({
  args: { room, voter, round, track: v.union(v.number(), v.null()) },
  handler: async (ctx, { room, voter, round, track }) => {
    checkKey(voter)
    const state = await ctx.db.get(room)
    if (!active(state) || state.round !== round) throw new ConvexError('Round closed')
    const votes = state.votes.filter(v => v.voter !== voter)
    if (track !== null) {
      if (!state.queue.slice(1).includes(track)) throw new ConvexError('Invalid selection')
      if (votes.length >= 200) throw new ConvexError('Room full')
      votes.push({ voter, track })
    }
    await ctx.db.patch(room, { votes })
  },
})

export const next = mutation({
  args: { room, host: v.string(), round },
  handler: async (ctx, { room, host, round }) => {
    const state = await ctx.db.get(room)
    if (!active(state) || state.host !== host) throw new ConvexError('Host required')
    if (state.round !== round) return
    const winner = rank(state.queue, state.votes)[0].track
    await ctx.db.patch(room, {
      queue: advance(state.queue, winner),
      round: round + 1,
      votes: [],
    })
  },
})
