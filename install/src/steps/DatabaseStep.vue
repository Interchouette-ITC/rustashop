<script setup>
import InstallShell from '../components/InstallShell.vue';

defineProps({
  db: { type: Object, required: true },
  dbCheck: { type: Object, default: null },
  busy: { type: Boolean, default: false },
  error: { type: String, default: '' },
});

defineEmits(['back', 'check', 'next']);
</script>

<template>
  <InstallShell title="Database">
    <p class="muted">Connection used for <code>DATABASE_URL</code>. Migrations stay on Make/Compose for now.</p>
    <label class="field">
      <span>Host</span>
      <input v-model="db.host" type="text" autocomplete="off" />
    </label>
    <label class="field">
      <span>Port</span>
      <input v-model.number="db.port" type="number" min="1" max="65535" />
    </label>
    <label class="field">
      <span>User</span>
      <input v-model="db.user" type="text" autocomplete="username" />
    </label>
    <label class="field">
      <span>Password</span>
      <input v-model="db.password" type="password" autocomplete="current-password" />
    </label>
    <label class="field">
      <span>Database</span>
      <input v-model="db.name" type="text" autocomplete="off" />
    </label>
    <p v-if="dbCheck?.success" class="ok">{{ dbCheck.message }}</p>
    <p v-else-if="error" class="err">{{ error }}</p>
    <template #actions>
      <button type="button" class="secondary" :disabled="busy" @click="$emit('back')">Back</button>
      <button type="button" class="secondary" :disabled="busy" @click="$emit('check')">
        {{ busy ? 'Testing…' : 'Test connection' }}
      </button>
      <button type="button" :disabled="busy || !dbCheck?.success" @click="$emit('next')">
        Continue
      </button>
    </template>
  </InstallShell>
</template>
