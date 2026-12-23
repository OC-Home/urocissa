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
  cacheBytes: number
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

export async function fetchLocationResources(signal?: AbortSignal): Promise<LocationResource[]> {
  return (await axios.get<LocationResource[]>('/get/resources/location', { signal })).data
}

export async function updateLocationResource(
  id: string,
  action: 'start' | 'pause' | 'install'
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

export async function clearLocationCache(id: string): Promise<LocationResource> {
  return (await axios.delete<LocationResource>(`/delete/resources/location/${id}/cache`)).data
}

export interface Coordinates {
  latitude: number
  longitude: number
}

export interface LocationArea {
  id: string
  name: string
  level: number
}

export interface MediaLocation {
  coordinates: Coordinates
  areas: LocationArea[]
  cluster: string
}

export interface MapArea extends LocationArea {
  count: number
  center: Coordinates
  rings: [longitude: number, latitude: number][][]
}

export interface MapPhoto {
  id: string
  name: string
  cacheVersion: number
  mediaType: 'image' | 'video'
  coordinates: Coordinates
}

export interface LocationMapData {
  path: LocationArea[]
  areas: MapArea[]
  total: number
  photoPageSize: number
  photos: MapPhoto[]
  clusters: string[]
}

export async function fetchLocationMap(
  area: string | undefined, query: string, cluster: string | undefined, page: number, signal: AbortSignal
): Promise<LocationMapData> {
  return (await axios.get<LocationMapData>('/get/location/map', {
    params: { area, query, cluster, page },
    signal
  })).data
}

export async function fetchMediaLocation(id: string, signal: AbortSignal): Promise<MediaLocation | null> {
  return (await axios.get<MediaLocation | null>(`/get/location/media/${id}`, { signal })).data
}
