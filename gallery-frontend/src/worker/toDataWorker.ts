import { rowSchema, rowWithOffsetSchema, databaseTimestampSchema } from '@type/schemas'
import {
  FetchDataMethod,
  Row,
  RowWithOffset,
  SlicedData,
  UnifiedData
} from '@type/types'
import { batchNumber, fixedBigRowHeight } from '@/type/constants'
import { layoutGalleryRow } from './galleryLayout'
import { enrichWithThumbhash } from '@utils/createData'

import axios from 'axios'

import { bindActionDispatch, createHandler } from 'typesafe-agent-events'
import { fromDataWorker, toDataWorker } from './workerApi'
import { z } from 'zod'
import { setupWorkerAxiosInterceptor } from './workerAxiosInterceptor'
import { clampRowDisplayRatios } from './thumbnailRatio'
import { readJwtExpiration } from '@/script/utils/hashTokenExpiryRegistry'

const shouldProcessBatch: number[] = []
const fetchedRowData = new Map<number, Row>()
let cachedSnapshot: number | undefined
let cachedTimeline = false
const postToMainData = bindActionDispatch(fromDataWorker, self.postMessage.bind(self))
const workerAxios = axios.create()

setupWorkerAxiosInterceptor(workerAxios, postToMainData.notification)

self.addEventListener('message', (e) => {
  const handler = createHandler<typeof toDataWorker>({
    fetchData: async (payload) => {
      const { fetchMethod, batch, timestamp, timestampToken } = payload

      // if there are too many batch are processed then try to terminate the oldest request
      if (fetchMethod === 'batch') {
        if (shouldProcessBatch.length >= 6) {
          shouldProcessBatch.shift()
        }
        shouldProcessBatch.push(batch)
      }

      const { result, startIndex, endIndex } = await fetchData(
        fetchMethod,
        batch,
        timestamp,
        timestampToken
      )

      if (result.size > 0) {
        const indices = Array.from({ length: endIndex - startIndex }, (_, i) => startIndex + i)

        const slicedDataArray: SlicedData[] = []
        for (const index of indices) {
          const getData = result.get(index)
          if (getData !== undefined) {
            slicedDataArray.push({
              index,
              data: getData.abstractData,
              hashToken: getData.hashToken,
              hashTokenExpiresAt: readJwtExpiration(getData.hashToken)
            })
          }
        }

        postToMainData.returnData({ batch: batch, slicedDataArray: slicedDataArray })
      }
    },
    fetchRow: async (payload) => {
      const {
        index,
        timestamp,
        windowWidth,
        groupByDay,
        timestampToken,
        subRowHeightScale,
        limitRatio
      } = payload

      const rowWithOffset = await fetchRow(
        index,
        timestamp,
        windowWidth,
        groupByDay,
        timestampToken,
        subRowHeightScale,
        limitRatio
      )

      postToMainData.fetchRowReturn({
        rowWithOffset,
        timestamp,
        subRowHeightScale,
        limitRatio
      })
    }
  })
  handler(e.data as ReturnType<(typeof toDataWorker)[keyof typeof toDataWorker]>)
})

/**
/**
 * Fetches a batch of data based on the provided batch index and timestamp.
 * Processes the fetched data into UnifiedData instances and accumulates them into a map.
 *
 * @param batchIndex - The index of the batch to fetch.
 * @param timestamp - The timestamp associated with the data fetch.
 * @returns A promise that resolves to a Map of data entries keyed by their index,
 *          or an object containing an error message and a warning flag if an error occurs.
 */
async function fetchData(
  fetchMethod: FetchDataMethod,
  index: number,
  timestamp: number,
  timestampToken: string
): Promise<{
  result: Map<
    number,
    {
      abstractData: UnifiedData & { thumbhashUrl: string | null; timestamp: number }
      hashToken: string
    }
  >
  startIndex: number
  endIndex: number
}> {
  let start: number
  let end: number
  switch (fetchMethod) {
    case 'batch': {
      const batchIndex = index
      start = batchIndex * batchNumber
      end = (batchIndex + 1) * batchNumber
      break
    }
    case 'single': {
      start = index
      end = index + 1
      break
    }
  }

  const fetchUrl = `/get/get-data?timestamp=${timestamp}&start=${start}&end=${end}`

  const response = await workerAxios.get(fetchUrl, {
    headers: {
      Authorization: `Bearer ${timestampToken}`
    }
  })
  const databaseTimestampArray = z.array(databaseTimestampSchema).parse(response.data)

  const data = new Map<
    number,
    {
      abstractData: UnifiedData & { thumbhashUrl: string | null; timestamp: number }
      hashToken: string
    }
  >()

  for (let i = 0; i < databaseTimestampArray.length; i++) {
    // Determine the current batch index based on the fetch method
    const currentBatchIndex = fetchMethod === 'batch' ? Math.floor(start / batchNumber) : index

    if (fetchMethod === 'batch' && !shouldProcessBatch.includes(currentBatchIndex)) {
      break // Stop processing further if the batch should no longer be processed
    }

    const item = databaseTimestampArray[i]
    const key = start + i

    if (item === undefined) {
      console.error(
        `Error processing item at ${fetchMethod === 'batch' ? 'batchIndex' : 'index'}: ${
          fetchMethod === 'batch' ? index : index
        }, ` + `batchNumber: ${batchNumber}, index: ${i}. Item is undefined.`
      )
      continue
    }

    const dataWithCorrectTimestamp = {
      ...item.abstractData,
      timestamp: item.timestamp
    }
    const enrichedData = enrichWithThumbhash(dataWithCorrectTimestamp)
    data.set(key, { abstractData: enrichedData, hashToken: item.token })

    if (i % 100 === 0) {
      // Yield after every 100 items
      await new Promise((resolve) => setTimeout(resolve, 0))
    }
  }

  return { result: data, startIndex: start, endIndex: end }
}

/**
 * Fetches a specific row of display elements based on the provided index and timestamp,
 * applies layout algorithms to arrange the elements within the specified window width,
 * and returns the row along with its offset.
 *
 * @param index - The index of the row to fetch.
 * @param timestamp - The timestamp associated with the data fetch.
 * @param windowWidth - The width of the window/container.
 * @returns A promise that resolves to a RowWithOffset object containing the row data and its offset,
 *          or undefined if an error occurs during fetching or parsing.
 */
async function fetchRow(
  index: number,
  timestamp: number,
  windowWidth: number,
  groupByDay: boolean,
  timestampToken: string,
  subRowHeightScale: number,
  limitRatio: boolean
): Promise<RowWithOffset> {
  if (cachedSnapshot !== timestamp || cachedTimeline !== groupByDay) {
    fetchedRowData.clear()
    cachedSnapshot = timestamp
    cachedTimeline = groupByDay
  }

  let row = fetchedRowData.get(index)

  if (row === undefined) {
    const response = await workerAxios.get<Row>(
      `/get/get-rows?index=${index}&timestamp=${timestamp}&timeline=${groupByDay}`,
      {
        headers: {
          Authorization: `Bearer ${timestampToken}`
        }
      }
    )
    row = rowSchema.parse(response.data)
    if (cachedSnapshot === timestamp && cachedTimeline === groupByDay) {
      fetchedRowData.set(row.rowIndex, structuredClone(row))
    }
  } else {
    row = structuredClone(row)
  }

  if (limitRatio) {
    row = clampRowDisplayRatios(row)
  }

  // Setting row.topPixelAccumulated
  row.topPixelAccumulated = row.rowIndex * fixedBigRowHeight

  row.rowHeight = layoutGalleryRow(row, windowWidth, subRowHeightScale)
  const offset = row.rowHeight - fixedBigRowHeight

  const rowWithOffset = rowWithOffsetSchema.parse({
    row: row,
    offset: offset,
    windowWidth
  })

  return rowWithOffset
}
