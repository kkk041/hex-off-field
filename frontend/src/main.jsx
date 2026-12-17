import { createRoot } from 'react-dom/client'
import App from './App.jsx'
import { desktop } from './api.js'
import DesktopUpdates from './DesktopUpdates.jsx'
import { applySiteAppearance, readSiteAppearance } from './site-appearance.js'
import './styles.css'
import './snow-ink.css'
import './client-controls.css'

applySiteAppearance(readSiteAppearance())
createRoot(document.getElementById('root')).render(desktop ? <DesktopUpdates><App /></DesktopUpdates> : <App />)
