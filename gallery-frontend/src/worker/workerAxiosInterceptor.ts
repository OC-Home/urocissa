import { AxiosInstance, AxiosError } from 'axios'
import { errorDisplay } from '@/script/utils/errorDisplay'

export function setupWorkerAxiosInterceptor(
  axiosInstance: AxiosInstance,
  notify: (payload: { text: string; color: 'error' }) => void
) {
  axiosInstance.interceptors.response.use(
    (response) => response,
    (error: AxiosError) => {
      if (error.response?.headers['x-session-expired'] === '1' && typeof BroadcastChannel !== 'undefined') {
        const channel = new BroadcastChannel('urocissa-session')
        channel.postMessage('verify')
        channel.close()
      }
      // Explicitly handling 500 for workers, passing others through
      if (error.response?.status === 500) {
        const errorMessage = errorDisplay(error)
        notify({ text: errorMessage, color: 'error' })
      }
      return Promise.reject(error)
    }
  )
}
