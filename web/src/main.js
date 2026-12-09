import { mount } from 'svelte'
import './app.css'
import { applyTheme, applyFontSize } from './lib/ui.js'

applyTheme()
applyFontSize()
import App from './App.svelte'

export default mount(App, { target: document.getElementById('app') })
