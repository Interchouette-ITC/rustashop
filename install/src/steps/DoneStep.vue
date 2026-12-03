<script setup>
import InstallShell from '../components/InstallShell.vue';

defineProps({
  result: { type: Object, default: null },
});
</script>

<template>
  <InstallShell title="Done">
    <p>Save these values:</p>
    <pre>{{ result?.admin_prefix }}</pre>
    <pre>{{ result?.admin_token }}</pre>
    <pre>{{ result?.database_url }}</pre>
    <p class="next">{{ result?.next_step }}</p>
    <p class="muted">Only supported disable: <code>mv install install.off</code></p>
  </InstallShell>
</template>
