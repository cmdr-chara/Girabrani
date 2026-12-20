import { defineSchema, defineTable } from 'convex/server'
import { v } from 'convex/values'

export default defineSchema({
  rooms: defineTable({
    host: v.string(),
    round: v.number(),
    queue: v.array(v.number()),
    votes: v.array(v.object({ voter: v.string(), track: v.number() })),
  }),
})
