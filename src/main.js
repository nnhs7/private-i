import { mount } from 'svelte';
import './app.css';
import App from './App.svelte';
import { applyTheme, savedTheme } from './themes.js';

applyTheme(savedTheme());
mount(App, { target: document.getElementById('app') });
