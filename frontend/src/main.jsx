import { guardDesktopWindow } from './DesktopGuard.js'
import { ClosePrompt } from './DesktopOptions.jsx'
import { createRoot } from 'react-dom/client'
import App from './App.jsx'
import { desktop } from './api.js'
import DesktopUpdates from './DesktopUpdates.jsx'
import { applySiteAppearance } from './site-appearance.js'
import './styles.css'
import './snow-ink.css'
import './client-controls.css'
import './room-music.css'
import './series-themes.css'
import './classic-themes.css'

if (desktop) guardDesktopWindow()
applySiteAppearance()
createRoot(document.getElementById('root')).render(desktop ? <><DesktopUpdates><App /></DesktopUpdates><ClosePrompt /></> : <App />)
