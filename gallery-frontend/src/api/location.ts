import axios from 'axios'
import type { ReindexJobAccepted } from './reindex'

export type LocationResourceState =
  | 'available'
  | 'queued'
  | 'downloading'
  | 'installing'
  | 'paused'
  | 'ready'
  | 'failed'

export interface LocationResource {
  id: string
  name: string
  state: LocationResourceState
  downloadedBytes: number
  totalBytes: number | null
  error: string | null
}

export interface LocationCluster {
  id: number
  label: string
  count: number
  latitude: number
  longitude: number
  samples: { id: string; name: string; cacheVersion: number }[]
}

export interface LocationPreview {
  totalGroups: number
  noCoordinates: number
  unmatched: number
  groups: LocationCluster[]
}

export async function fetchLocationResources(): Promise<LocationResource[]> {
  return (await axios.get<LocationResource[]>('/get/resources/location')).data
}

export async function updateLocationResource(
  id: string,
  action: 'start' | 'pause'
): Promise<LocationResource> {
  return (await axios.post<LocationResource>(`/put/resources/location/${id}/${action}`)).data
}

export async function startLocationJob(radiusMeters: number): Promise<ReindexJobAccepted> {
  return (await axios.post<ReindexJobAccepted>('/put/location/jobs', { radiusMeters })).data
}

export async function fetchLocationPreview(jobId: string, page: number): Promise<LocationPreview> {
  return (await axios.get<LocationPreview>(`/get/location/jobs/${jobId}/groups`, {
    params: { page }
  })).data
}

export async function applyLocationTags(jobId: string, groupId?: number): Promise<void> {
  await axios.post(`/put/location/jobs/${jobId}/tags`, { groupId })
}
