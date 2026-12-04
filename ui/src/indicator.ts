// The Indicatore's page (#25): its own entry, without the settings window.
import { mount } from 'svelte'
import Indicator from './Indicator.svelte'

export default mount(Indicator, {
  target: document.getElementById('app')!,
})
