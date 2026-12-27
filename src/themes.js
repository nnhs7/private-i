export const THEMES = [
  { id: 'night', name: '심야', dark: true, sky: ['#2b2160', '#5b3a8c', '#c85f7e'] },
  { id: 'fog', name: '안개', dark: false, sky: ['#a9c9de', '#cfe0e8', '#f3ead6'] },
  { id: 'milk', name: '딸기우유', dark: false, sky: ['#ffb3cf', '#ffd0b8', '#fff0c9'] },
  { id: 'term', name: '단말기', dark: true, sky: ['#0b3b36', '#17665a', '#5aa57e'] },
];

export const savedTheme = () => THEMES.find((t) => t.id === localStorage.getItem('theme')) ?? THEMES[0];

export function applyTheme(theme) {
  localStorage.setItem('theme', theme.id);
  document.documentElement.dataset.theme = theme.id;
}
