# Contrato: servicios del núcleo y puertos de infraestructura

`tolocha-core` define los **puertos** (traits) que necesita. `tolocha-store`, `tolocha-net` (crate
de red) y la plataforma los implementan. La aplicación los inyecta al arrancar (`tolocha-app`). Así
el núcleo se prueba con dobles en memoria (principios III y IV).

## Puertos (definidos en `tolocha-core::ports`)

```rust
/// Descarga de listas y logos. Implementación real en `tolocha-net`; doble en tests.
pub trait Fetcher: Send + Sync {
    /// Abre una descarga en streaming. Respeta los tiempos máximos (R-05) y las cabeceras.
    fn open(&self, req: FetchRequest, cancel: &CancelToken) -> Result<Box<dyn Read + Send>, FetchError>;
}
pub struct FetchRequest { pub url: SecretUrl, pub user_agent: Option<String>, pub referrer: Option<String> }

/// Persistencia de listas, favoritos, historial, grupos ocultos, ajustes y snapshots.
/// Origen tal como se persiste: las URLs con credenciales solo en forma redactada (url = None);
/// `Library` completa la URL desde `SecretStore`.
pub enum StoredSource {
    Url { url: Option<SecretUrl>, redacted: RedactedUrl, has_secret: bool },
    File { path: PathBuf },
    ImportedFile { original_name: String, stored: PathBuf },
}

pub trait Store: Send + Sync {
    fn playlists(&self) -> Result<Vec<StoredPlaylist>, StoreError>;
    fn upsert_playlist(&self, p: &PlaylistDraft) -> Result<PlaylistId, StoreError>; // DuplicateName si choca
    fn delete_playlist(&self, id: PlaylistId) -> Result<(), StoreError>;      // borra en cascada
    fn record_load(&self, id: PlaylistId, outcome: &LoadOutcome, success_at: Option<Timestamp>,
                   content_hash: Option<[u8; 32]>) -> Result<(), StoreError>;
    fn touch_used(&self, id: PlaylistId, at: Timestamp) -> Result<(), StoreError>;
    fn load_snapshot(&self, id: PlaylistId) -> Result<Option<PlaylistSnapshot>, StoreError>;
    fn save_snapshot(&self, id: PlaylistId, s: &PlaylistSnapshot) -> Result<(), StoreError>; // atómico
    fn favorites(&self, id: PlaylistId) -> Result<Vec<Favorite>, StoreError>;
    fn set_favorites(&self, id: PlaylistId, favs: &[Favorite]) -> Result<(), StoreError>;
    fn record_play(&self, id: PlaylistId, key: &ChannelKey, name: &str, at: Timestamp) -> Result<(), StoreError>;
    fn history(&self, id: PlaylistId) -> Result<Vec<HistoryEntry>, StoreError>;
    fn clear_history(&self, id: PlaylistId) -> Result<(), StoreError>;
    fn hidden_groups(&self, id: PlaylistId) -> Result<HashSet<String>, StoreError>;
    fn set_group_hidden(&self, id: PlaylistId, group_norm: &str, hidden: bool) -> Result<(), StoreError>;
    fn settings(&self) -> Result<Settings, StoreError>;
    fn save_settings(&self, s: &Settings) -> Result<(), StoreError>;
}

/// Almacén de secretos: llavero del sistema o archivo de reserva solo del propietario (FR-046).
pub trait SecretStore: Send + Sync {
    fn kind(&self) -> SecretBackend;                       // System | OwnerOnlyFile
    fn put(&self, id: PlaylistId, url: &SecretUrl) -> Result<(), SecretError>;
    fn get(&self, id: PlaylistId) -> Result<Option<SecretUrl>, SecretError>;
    fn delete(&self, id: PlaylistId) -> Result<(), SecretError>;
}

/// Caché de logos (FR-013).
pub trait LogoCache: Send + Sync {
    fn get(&self, logo_url: &str) -> LogoLookup;           // Hit(path) | Miss | RecentlyFailed
    fn store(&self, logo_url: &str, bytes: &[u8]) -> Result<PathBuf, StoreError>;
    fn mark_failed(&self, logo_url: &str);
}

pub trait Clock: Send + Sync { fn now(&self) -> Timestamp; fn monotonic(&self) -> Instant; }

/// Idioma del sistema para los ajustes por defecto (research.md R-21).
pub trait SystemLocale: Send + Sync { fn locale(&self) -> Option<String>; }
```

## Servicios del núcleo (API pública que consume la UI)

| Servicio | Responsabilidad | Requisitos |
|---|---|---|
| `m3u::Parser` | Parseo incremental tolerante → `PlaylistSnapshot` | FR-002, FR-003, [m3u-grammar.md](./m3u-grammar.md) |
| `Library` | Alta, edición, borrado, activación y actualización de listas; publicación atómica de snapshots; conciliación de claves | FR-001…FR-010, FR-033…FR-035 |
| `RefreshScheduler` | Decide qué listas actualizar (al arrancar, diaria) sin bloquear | FR-007, FR-008 |
| `Navigator` | Grupos visibles en orden, canales de un grupo, vecino anterior/siguiente circular, salto por número | FR-011, FR-015, FR-016, FR-038 |
| `SearchIndex` | Búsqueda normalizada y tolerante a erratas con ámbito | FR-023…FR-027 |
| `Favorites` / `History` | Marcar, reordenar, estado disponible/no disponible; historial ≤ 50 | FR-028…FR-032, FR-035 |
| `playback::Session` | Máquina de estados de reproducción | FR-017…FR-021, [player-engine.md](./player-engine.md) |
| `redact` | Redacción de URLs para pantalla y registros | FR-045 |

## Concurrencia

- El hilo de UI solo llama a métodos que no hacen E/S: consultas sobre el `Arc<PlaylistSnapshot>`
  vigente, `SearchIndex::query` (presupuesto < 100 ms; en la práctica, unos pocos ms) y envío de
  comandos.
- La E/S (descarga, parseo, SQLite, logos) se ejecuta en un pequeño conjunto de hilos de trabajo
  que se comunican con la UI por canales; los resultados vuelven al hilo de UI con el mecanismo de
  invocación en el bucle de eventos del toolkit (principio I).
- Toda operación larga acepta un `CancelToken`.

## Errores

Cada crate define su enumeración de errores con `thiserror` (`FetchError`, `StoreError`,
`SecretError`, `EngineError`, `LoadError`). Solo `tolocha-app` usa `anyhow`. Los `Display` de
error nunca incluyen URLs sin redactar.
