<script>
  import sheet from '../assets/android.png';

  const ROWS = ['summary', 'record', 'sort', 'away', 'late'];
  let { state } = $props();
</script>

<div class="sprite" style:background-image="url({sheet})" style:background-position-y="{ROWS.indexOf(state) * 25}%" aria-hidden="true"></div>

<style>
  .sprite {
    width: 100%; aspect-ratio: 1; image-rendering: pixelated;
    background-size: 800% 500%; animation: frames 1.2s steps(8) infinite;
  }
  @keyframes frames { to { background-position-x: 114.2857%; } }
</style>
