import { useEffect, useState } from 'react'
import { requestAvatar } from './api.js'

export default function Avatar({ person, large = false, preview }) {
  const [image, setImage] = useState(null)
  const { id, avatarUpdatedAt } = person

  useEffect(() => {
    if (!avatarUpdatedAt) return
    const controller = new AbortController()
    let url
    requestAvatar(id, avatarUpdatedAt, controller.signal).then(blob => {
      if (controller.signal.aborted) return
      url = URL.createObjectURL(blob)
      setImage({ id, version: avatarUpdatedAt, url })
    }).catch(() => {})
    return () => {
      controller.abort()
      if (url) URL.revokeObjectURL(url)
    }
  }, [id, avatarUpdatedAt])

  const url = preview ?? (image?.id === id && image?.version === avatarUpdatedAt ? image.url : null)
  return <span className={`avatar tone-${id % 5}${large ? ' large' : ''}`} aria-hidden="true">
    {url ? <img src={url} alt="" onError={preview ? undefined : () => setImage(null)} /> : Array.from(person.nickname)[0]?.toUpperCase()}
  </span>
}
