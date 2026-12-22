import { MyLexer, MyParser, MyVisitor } from '@/script/lexer/lexer'
import type { ExpressionCstNode } from '@/type/MyParserCst'
import { getArrayValue } from '@/script/utils/getter'

const albumExclusion = 'not(type:"album")'
const visitor = new MyVisitor()

function labelForFilter(filter: unknown, fallback: string): string {
  if (typeof filter !== 'object' || filter === null) return fallback
  if ('Album' in filter && typeof filter.Album === 'boolean') {
    return filter.Album ? '已加入相册' : '未加入相册'
  }
  if ('ExtType' in filter) {
    if (filter.ExtType === 'image') return '照片'
    if (filter.ExtType === 'video') return '视频'
    if (filter.ExtType === 'album') return '相册'
  }
  for (const value of Object.values(filter)) {
    if (typeof value === 'string' && value !== '') return value
  }
  return fallback
}

export function describeGalleryFilters(query: string) {
  const source = query.trim()
  if (source === '') return { chips: [], mediaOnly: false }

  const fallback = { chips: [{ label: source, remainingQuery: '' }], mediaOnly: false }
  const lexed = MyLexer.tokenize(source)
  if (lexed.errors.length > 0) return fallback
  const parser = new MyParser()
  parser.input = lexed.tokens
  const expression = parser.expression() as ExpressionCstNode
  if (parser.errors.length > 0) return fallback

  const and = expression.children.andExpression?.[0]?.children
  const boundaries = and
    ? [
        getArrayValue(and.OpenParenthesis, 0).startOffset,
        ...(and.Comma ?? []).map((token) => token.startOffset),
        getArrayValue(and.CloseParenthesis, 0).startOffset
      ]
    : [-1, source.length]
  const parts = (and?.expression ?? [expression]).map((part, index) => ({
    raw: source.slice(getArrayValue(boundaries, index) + 1, boundaries[index + 1]).trim(),
    filter: visitor.visit(part)
  }))
  const mediaOnly = parts.some(({ raw, filter }) =>
    raw === albumExclusion ||
    (typeof filter === 'object' && filter !== null && 'ExtType' in filter &&
      (filter.ExtType === 'image' || filter.ExtType === 'video'))
  )
  const chips = parts.flatMap(({ raw, filter }, index) => {
    // Advanced search adds the media constraint immediately before its membership filter.
    const next = parts[index + 1]?.filter
    if (raw === albumExclusion && typeof next === 'object' && next !== null &&
        'Album' in next && typeof next.Album === 'boolean') return []

    const membership = typeof filter === 'object' && filter !== null &&
      'Album' in filter && typeof filter.Album === 'boolean'
    const firstRemoved = membership && parts[index - 1]?.raw === albumExclusion ? index - 1 : index
    const remaining = parts.filter((_, i) => i < firstRemoved || i > index).map((p) => p.raw)
    return [{
      label: labelForFilter(filter, raw),
      remainingQuery: remaining.length > 1 ? `and(${remaining.join(', ')})` : (remaining[0] ?? '')
    }]
  })
  return { chips, mediaOnly }
}
