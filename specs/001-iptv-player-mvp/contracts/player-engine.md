# Contrato: motor de reproducción (`tolocha-player`)

La interfaz y la aplicación dependen solo de este trait (principio III). La implementación real usa
libmpv (`MpvEngine`); los tests usan `FakeEngine`, que emite eventos programados.

```rust
/// Petición de reproducción: todo lo que el motor necesita para abrir un canal.
pub struct PlayRequest {
    pub url: SecretUrl,                 // nunca se registra en claro
    pub protocol: StreamProtocol,       // Unsupported nunca llega aquí (la sesión lo filtra)
    pub user_agent: Option<String>,     // ya resuelto: canal > lista > predeterminado de la app
    pub referrer: Option<String>,
}

pub enum EngineEvent {
    Opening,
    FirstFrame { elapsed: Duration },                   // marca el fin del zapping (SC-004)
    Buffering { percent: u8 },
    Playing,
    StreamLost,                                         // corte de red o EOF inesperado en directo
    Failed(EngineError),
    VideoParams { width: u32, height: u32, interlaced: bool, hwdec: Option<String> },
    FrameReady,                                         // hay un fotograma nuevo para dibujar
}

pub enum EngineError { Network, Http(u16), Decode, Unsupported, Timeout, Internal }

pub trait PlayerEngine: Send {
    /// Abre el stream. Cancela cualquier reproducción en curso. No bloquea: el progreso llega
    /// por eventos.
    fn play(&mut self, req: PlayRequest) -> Result<(), EngineError>;
    fn stop(&mut self);
    /// Canal por el que el motor publica eventos; se consume fuera del hilo de UI.
    fn events(&self) -> Receiver<EngineEvent>;
}

/// Superficie de vídeo integrada bajo la interfaz. Se invoca SOLO desde el hilo de render
/// de la UI, con el contexto gráfico activo.
pub trait VideoSurface {
    fn init(&mut self, gl: &GlContextInfo) -> Result<(), EngineError>;
    /// Dibuja el último fotograma en el framebuffer indicado, con el tamaño dado.
    fn render(&mut self, fb: FramebufferTarget, size: PhysicalSize);
    /// Notifica que el fotograma ya se presentó (necesario para la sincronización de vídeo).
    fn report_swap(&mut self);
    fn deinit(&mut self);
}
```

## Sesión de reproducción (`tolocha-core::playback::Session`)

Lógica pura, sin motor real: consume `EngineEvent` y un reloj (`Clock`), y produce el estado de la
máquina de [data-model.md](../data-model.md#reproducción-fr-017-fr-019-fr-020). Concentra todas
las reglas de la especificación:

- `Unsupported` → `Failed(UnsupportedFormat)` sin llamar a `play` (FR-022a).
- Sin `FirstFrame` en 10 s → `stop()` y `Failed(Timeout)` (FR-019).
- `StreamLost` en `Playing` → `Reconnecting(1..=3)` con esperas de 1, 2 y 4 s; al agotarse,
  `Failed` (FR-020).
- Un nuevo `play` o `stop` cancela de inmediato temporizadores y reintentos.
- Emite `PlaybackEvent::Played` al recibir `FirstFrame` (no al pulsar). La sesión no escribe en
  el almacén: el historial (US5) consume el evento y llama a `Store::record_play`.

Los tests de la sesión usan `FakeEngine` y un reloj simulado: cubren cada transición sin red ni
vídeo.

## Requisitos de la implementación libmpv

Ver [research.md](../research.md), R-03/R-04: opciones de mpv, decodificación por hardware,
desentrelazado y cabeceras. La implementación es el único módulo con `unsafe` permitido en este
crate (FFI aislado, principio II) y no expone tipos de libmpv fuera de él.
