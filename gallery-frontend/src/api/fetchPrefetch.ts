import axios from 'axios'
import { Prefetch, PrefetchReturn, type GallerySortOrder } from '@type/types'
import { prefetchReturnSchema } from '@type/schemas'

interface PrefetchOptions {
  signal?: AbortSignal
  randomSeed?: number
}

export async function prefetch(
  filterJsonString: string | null,
  priorityId: string | undefined = 'default',
  sortOrder: GallerySortOrder = 'descending',
  locate: null | string = null,
  options?: PrefetchOptions
): Promise<PrefetchReturn> {
  void priorityId

  const axiosResponse = await axios.post<Prefetch>('/get/prefetch', filterJsonString, {
    params: {
      locate: locate ?? undefined,
      sort: sortOrder,
      ...(options?.randomSeed === undefined ? {} : { random_seed: options.randomSeed })
    },
    headers: {
      'Content-Type': 'application/json'
    },
    ...(options?.signal === undefined ? {} : { signal: options.signal, timeout: 15_000 })
  })

  const prefetchReturn = prefetchReturnSchema.parse(axiosResponse.data)

  return prefetchReturn
}
