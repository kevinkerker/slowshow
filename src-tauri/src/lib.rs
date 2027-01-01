//! Slowshow — digitaler Bilderrahmen für Android-Tablets.
//!
//! Aufbau des Backends (siehe auch CLAUDE.md, Abschnitt „Architekturregel"):
//!
//! | Modul       | Aufgabe                                        | Anforderung        |
//! |-------------|------------------------------------------------|--------------------|
//! | `model`     | Konfiguration und Quellen                      | FA-42              |
//! | `config`    | Persistenz der Konfiguration                   | FA-42, FA-45       |
//! | `secrets`   | verschlüsselte Zugangsdaten                    | NF-05              |
//! | `decode`    | Dekodierung, EXIF, Skalierung                  | FA-04, NF-12, NF-13|
//! | `cache`     | permanenter Ringpuffer                         | FA-26, FA-27       |
//! | `sources`   | WebDAV und Nextcloud                           | FA-21, FA-23       |
//! | `sync`      | Delta-Synchronisierung                         | FA-28, NF-14       |
//! | `playlist`  | Reihenfolge und Fortschritt                    | FA-01, FA-03, FA-08|
//! | `schedule`  | Zeitplan, Helligkeit, Nachtmodus               | FA-52–54           |
//! | `remote`    | Heimnetz-Steuerung per REST                    | FA-55              |
//! | `smart_home`| Smart-Home-Ansicht hinter dem Tipp in die Mitte| FA-46              |
//! | `commands`  | Schnittstelle zum Frontend                     | —                  |

pub mod android_bridge;
pub mod battery;
pub mod brightness;
pub mod cache;
pub mod commands;
pub mod config;
pub mod control;
pub mod decode;
pub mod focal;
pub mod geo;
pub mod mail;
pub mod maintenance;
pub mod media_server;
pub mod model;
pub mod mqtt;
pub mod orientation;
pub mod playlist;
pub mod remote;
pub mod schedule;
pub mod scheduler;
pub mod secrets;
pub mod smart_home;
pub mod sources;
pub mod state;
pub mod storage;
pub mod sync;
pub mod upnp;

use mqtt::MqttService;
use remote::RemoteServer;
use state::{events, AppState};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::{Emitter, Manager};
use upnp::UpnpService;

/// Gesetzt, sobald die App wirklich beendet wird.
///
/// Anlass: nach einem Neuinstallieren ueber die laufende App starb der Prozess
/// mit `FORTIFY: pthread_mutex_lock called on a destroyed mutex`. Die drei
/// Hintergrundschleifen liefen endlos und griffen ueber `app.state::<…>()`
/// weiter auf den Zustand zu, den Tauri beim Beenden schon abgeraeumt hatte.
///
/// Zwei Sicherungen, weil eine allein eine Luecke laesst: der Abbruch der
/// Aufgaben greift sofort, wenn sie an einem `await` stehen — das ist fast
/// immer der Fall, weil sie den Grossteil der Zeit auf den naechsten Takt
/// warten. Diese Marke faengt den Rest ab, falls eine Aufgabe gerade zwischen
/// zwei Wartepunkten rechnet.
static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

/// Laeuft die App noch? Von den Hintergrundschleifen an jedem Takt geprueft.
fn still_running() -> bool {
    !SHUTTING_DOWN.load(Ordering::Relaxed)
}

/// Laufende Hintergrundaufgaben, damit sie beim Beenden abgebrochen werden.
#[derive(Default)]
struct BackgroundTasks(std::sync::Mutex<Vec<tauri::async_runtime::JoinHandle<()>>>);

/// Groesse einer Logdatei, bevor rotiert wird (E-45).
///
/// Zwei Megabyte sind bei rund 100 Byte je Zeile etwa 20 000 Zeilen — im
/// ruhigen Betrieb Wochen, waehrend eines grossen Abgleichs Tage.
const LOG_MAX_FILE_BYTES: u128 = 2_000_000;
/// Wie viele rotierte Logdateien liegen bleiben. Drei mal zwei Megabyte sind
/// auf einem Tablet nichts, decken aber jeden Siebentagetest ab.
const LOG_KEEP_FILES: usize = 3;

/// Eine Logzeile: `2026-09-02 20:39:51+0200 [INFO] slowshow_lib::sync: Text`.
///
/// Als eigene Funktion, damit die Form pruefbar ist — das Plugin selbst laesst
/// sich im Test nicht laden.
fn log_line(now: &str, level: log::Level, target: &str, message: &std::fmt::Arguments) -> String {
    format!("{now} [{level}] {target}: {message}")
}

/// Wie oft der Zeitgeber prüft, ob eine Quelle synchronisiert werden muss (FA-28).
const SYNC_TICK: Duration = Duration::from_secs(60);
/// Wie oft Zeitplan und Helligkeit ausgewertet werden (FA-52–54).
const DISPLAY_TICK: Duration = Duration::from_secs(20);
/// Wie oft der Cache-Index auf die Platte geschrieben wird.
///
/// Bewusst selten: im Dauerbetrieb wäre häufiges Schreiben unnötige Last auf
/// dem Flash-Speicher (R-08).
const FLUSH_TICK: Duration = Duration::from_secs(120);

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // NF-02: ein Panic in einer Hintergrundaufgabe soll im Log auftauchen,
    // statt die App still zu beenden.
    std::panic::set_hook(Box::new(|info| {
        log::error!("Panic: {info}");
        eprintln!("Panic: {info}");
    }));

    let builder = tauri::Builder::default()
        // Ohne Logger verschwinden alle `log::`-Ausgaben spurlos — auf Android
        // erst recht. Das betrifft nicht nur die Fehlersuche: FA-09 verlangt,
        // dass uebersprungene HEIC-Dateien "im Log vermerkt" werden, und der
        // 7-Tage-Dauertest aus Abschnitt 5.2 waere sonst nicht auswertbar.
        //
        // Ziel ist Stdout (auf Android = logcat) und eine Datei im
        // App-Verzeichnis, die sich nach einem Dauerlauf per adb holen laesst.
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                // Zeitstempel je Zeile (E-45). Auf Android schreibt das Plugin
                // von sich aus nur `[Ziel] Text` — im Logcat steht die Zeit
                // davor, in der Datei nicht. Die Datei ist aber das, was man
                // nach einem Ausfall per adb holt; ohne Zeit liess sich der
                // Abriss des Logs keinem Ereignis zuordnen. Mit Zeitzonen-
                // versatz, weil `chrono::Local` auf Android auf UTC
                // zurueckfallen kann: `+0000` sagt dann ehrlich, was es ist.
                .format(|out, message, record| {
                    out.finish(format_args!(
                        "{}",
                        log_line(
                            &chrono::Local::now()
                                .format("%Y-%m-%d %H:%M:%S%z")
                                .to_string(),
                            record.level(),
                            record.target(),
                            message,
                        )
                    ))
                })
                // 40 KB und eine einzige Datei (Vorgabe) reichten fuer knapp
                // zwei Stunden Takt. Der Siebentagetest aus Abschnitt 5.2
                // braucht Tage.
                .max_file_size(LOG_MAX_FILE_BYTES)
                .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepSome(LOG_KEEP_FILES))
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        // Bilder gehen ausschließlich über dieses Protokoll ans Frontend —
        // nie über IPC (NF-13, R-03).
        .register_uri_scheme_protocol("slowshow", |ctx, request| {
            serve_image(ctx.app_handle(), request)
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::set_config,
            commands::export_config,
            commands::import_config,
            commands::get_display_state,
            commands::current_slide,
            commands::next_slide,
            commands::prev_slide,
            commands::set_playing,
            commands::is_playing,
            commands::prefetch_window,
            commands::image_info,
            commands::exclude_image,
            commands::include_image,
            commands::rotate_image,
            commands::image_page,
            commands::release_quarantine,
            commands::quarantine_count,
            commands::resync_mailbox,
            commands::cancel_resync,
            commands::diagnostic_report,
            commands::storage_breakdown,
            commands::check_database,
            commands::repair_database,
            commands::fetch_log,
            commands::last_fetch,
            commands::playback_stats,
            commands::restart_cycle,
            commands::reset_history,
            commands::allowed_senders,
            commands::remove_allowed_sender,
            commands::filter_facets,
            commands::set_frame_orientation,
            commands::set_display_size,
            commands::app_version,
            commands::apply_orientation,
            commands::cache_stats,
            commands::cache_storage_status,
            commands::move_cache_storage,
            commands::cancel_cache_move,
            commands::switch_missing_sd_to_device,
            commands::source_counts,
            commands::source_video_counts,
            commands::nearby_photos,
            commands::media_server_port,
            commands::add_source,
            commands::update_source,
            commands::remove_source,
            commands::set_mqtt_password,
            commands::has_mqtt_password,
            commands::mqtt_status,
            commands::mqtt_reconnect,
            commands::test_source,
            commands::list_subfolders,
            commands::list_nextcloud_albums,
            commands::sync_now,
            commands::rescan_metadata,
            commands::open_smart_home,
            commands::open_geo_uri,
        ])
        .setup(|app| {
            #[cfg(target_os = "android")]
            app.handle().plugin(tauri_plugin_android_fs::init())?;

            // Desktop-Nebenprodukt (Lastenheft 1.3): zweiter Start holt das
            // vorhandene Fenster nach vorn statt eine zweite Instanz zu öffnen.
            #[cfg(desktop)]
            app.handle()
                .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
                    if let Some(win) = app.get_webview_window("main") {
                        let _ = win.show();
                        let _ = win.set_focus();
                    }
                }))?;

            let data_dir = app
                .path()
                .app_local_data_dir()
                .map_err(|e| format!("Datenverzeichnis nicht ermittelbar: {e}"))?;
            log::info!("Datenverzeichnis: {}", data_dir.display());

            let state = AppState::new(&data_dir)?;
            app.manage(state);

            // Die Ausrichtung (E-26) wird hier bewusst *nicht* gesetzt.
            //
            // `_start_app` läuft auf einem eigenen Thread, `onCreate` kehrt
            // sofort zurück, und `nativeRegisterActivity` rennt damit gegen
            // dieses `setup`. Ein Aufruf an dieser Stelle trifft die JNI-Brücke
            // mal und mal nicht — am Gerät gemessen: er lief ins Leere. Das
            // Frontend ruft `apply_orientation`, sobald die WebView steht; dann
            // ist die Brücke sicher da.
            app.manage(RemoteServer::default());
            app.manage(MqttService::default());
            app.manage(UpnpService::default());
            app.manage(media_server::MediaServer::start(app.handle().clone()));
            app.manage(BackgroundTasks::default());
            // FA-46: die native Ansicht meldet ihr Schliessen ueber JNI und
            // braucht dafuer den Handle; der Zustand muss vorher stehen.
            app.manage(smart_home::SmartHomeView::default());
            smart_home::register_app(app.handle());

            // Erst der Zustand, dann das Fenster (E-54, NF-01).
            //
            // Tauri legt die Fenster aus `tauri.conf.json` *vor* diesem Hook
            // an. Die WebView laedt ihr Buendel aus dem APK in Millisekunden
            // und ruft `get_config`, waehrend `AppState::new` bei einigen
            // tausend Bildern noch den Index liest. Die Antwort war dann
            // "state not managed for field `state`", und der Rahmen blieb
            // dunkel — am Geraet reproduzierbar, je groesser der Index, desto
            // sicherer. Deshalb steht dort `create: false`, und das Fenster
            // entsteht hier, wenn jeder Befehl beantwortbar ist. Der Test
            // `fenster_entstehen_erst_nach_dem_zustand_e_54` haelt die
            // Konfiguration darauf fest; die Reihenfolge selbst braucht eine
            // laufende App und ist am Geraet nachgewiesen.
            for window in app.config().app.windows.iter().filter(|w| !w.create) {
                tauri::WebviewWindowBuilder::from_config(app.handle(), window)?.build()?;
            }

            // FA-55: Heimnetz-Steuerung starten, falls konfiguriert.
            let handle = app.handle().clone();
            handle.state::<RemoteServer>().apply_config(&handle);
            handle.state::<MqttService>().apply_config(&handle);
            // E-47: der Rahmen als Medienrenderer, ohne Eingabe auffindbar.
            handle.state::<UpnpService>().apply_config(&handle);
            watch_state_for_mqtt(&handle);

            spawn_background_tasks(app.handle().clone());
            Ok(())
        });

    builder
        .build(tauri::generate_context!())
        .expect("Slowshow konnte nicht gestartet werden")
        .run(|app, event| {
            // Index sichern, damit nach einem Stromausfall (R-08) nichts
            // verloren geht. Das ist billig und darf ruhig oft passieren.
            if matches!(
                event,
                tauri::RunEvent::Exit | tauri::RunEvent::ExitRequested { .. }
            ) {
                app.state::<AppState>().flush();
            }

            // Den Heimnetz-Server nur beim echten Beenden abschalten.
            // `ExitRequested` feuert auf Android auch, wenn die Activity nur
            // neu aufgebaut wird — dann liefe die Steuerung aus FA-55 nach
            // einer Drehung oder einem Konfigurationswechsel nicht mehr.
            if matches!(event, tauri::RunEvent::Exit) {
                // Reihenfolge: erst die Schleifen anhalten, dann die Dienste.
                // Andersherum koennte ein Takt dazwischenfunken und einen
                // gerade abgeschalteten Dienst noch einmal anfassen.
                SHUTTING_DOWN.store(true, Ordering::Relaxed);
                if let Ok(mut guard) = app.state::<BackgroundTasks>().0.lock() {
                    for handle in guard.drain(..) {
                        handle.abort();
                    }
                }
                app.state::<RemoteServer>().stop();
                app.state::<MqttService>().stop();
            }
        });
}

/// Liefert ein Bild aus dem Cache aus.
///
/// Die Id wird vom Cache gegen den Index geprüft; eine manipulierte URL kann
/// deshalb keine beliebige Datei vom Gerät ausliefern.
/// Präfix, an dem das Asset-Protokoll ein Vorschaubild erkennt (E-25).
///
/// Muss mit `THUMB_PREFIX` in `src/lib/api.ts` übereinstimmen; die Grenze
/// prüft kein Compiler.
pub const THUMB_PREFIX: &str = "t_";

fn serve_image(
    app: &tauri::AppHandle,
    request: tauri::http::Request<Vec<u8>>,
) -> tauri::http::Response<Vec<u8>> {
    let not_found = || {
        tauri::http::Response::builder()
            .status(404)
            .body(Vec::new())
            .expect("statische Antwort")
    };

    let path = request.uri().path();
    let Some(name) = path.rsplit('/').next().filter(|s| !s.is_empty()) else {
        return not_found();
    };

    // Vorschaubilder tragen ein Präfix statt eines eigenen Pfadsegments (E-25).
    //
    // `convertFileSrc` steckt die Id per `encodeURIComponent` in *ein* Segment;
    // aus `thumb/<id>` würde `thumb%2F<id>`, und ein Aufteilen am Schrägstrich
    // ginge ins Leere. Ein Präfix aus Buchstabe und Unterstrich übersteht die
    // Kodierung unverändert und kann mit keiner Id kollidieren, weil Ids
    // hexadezimal sind.
    let (want_thumb, id) = match name.strip_prefix(THUMB_PREFIX) {
        Some(rest) => (true, rest),
        None => (false, name),
    };
    if id.is_empty() {
        return not_found();
    }

    let state = app.state::<AppState>();

    // Ein Fremdbild (E-52) liegt nicht im Cache, sondern im Speicher — und
    // nur, solange es haengt. Kein Zwischenspeichern: die naechste Tuerklingel
    // bekommt zwar eine neue Id, aber sicher ist sicher.
    if !want_thumb && crate::state::is_external_id(id) {
        return match state.read_external(id) {
            Some(bytes) => tauri::http::Response::builder()
                .status(200)
                .header("Content-Type", "image/jpeg")
                .header("Content-Length", bytes.len().to_string())
                .header("Cache-Control", "no-store")
                .body(bytes)
                .unwrap_or_else(|_| not_found()),
            None => not_found(),
        };
    }

    let Ok(mut cache) = state.cache.lock() else {
        return not_found();
    };
    if want_thumb {
        // Braucht `&mut`, weil die Größe des erzeugten Vorschaubilds in den
        // Index nachgetragen wird.
        let Some(bytes) = cache.read_or_make_thumb(id) else {
            log::debug!("Nicht im Cache: {name}");
            return not_found();
        };
        return tauri::http::Response::builder()
            .status(200)
            .header("Content-Type", "image/jpeg")
            .header("Content-Length", bytes.len().to_string())
            .header("Cache-Control", "public, max-age=86400")
            .body(bytes)
            .unwrap_or_else(|_| not_found());
    }

    let range_header = request.headers().get("range").and_then(|v| v.to_str().ok());
    let Some(payload) = cache.read_media(id, range_header) else {
        log::debug!("Nicht im Cache: {name}");
        return not_found();
    };

    let mut builder = tauri::http::Response::builder()
        .header("Content-Type", payload.content_type)
        .header("Accept-Ranges", "bytes")
        .header("Content-Length", payload.bytes.len().to_string())
        .header("Cache-Control", "public, max-age=86400");
    if let Some((start, end)) = payload.range {
        builder = builder.status(206).header(
            "Content-Range",
            format!("bytes {start}-{end}/{}", payload.total_len),
        );
    } else {
        builder = builder.status(200);
    }
    builder.body(payload.bytes).unwrap_or_else(|_| not_found())
}

/// Meldet Zustandsänderungen an den MQTT-Dienst.
///
/// Die App verschickt ihre Änderungen ohnehin schon als Tauri-Ereignisse an das
/// Frontend. MQTT hängt sich hier als zweiter Abnehmer an, statt dass jede
/// Stelle im Code zusätzlich MQTT benachrichtigen müsste — das wäre eine
/// Aufrufstelle, die man beim nächsten Feature vergisst.
fn watch_state_for_mqtt(app: &tauri::AppHandle) {
    use tauri::Listener;

    for event in [
        events::SLIDE,
        events::SYNC,
        events::SYNC_PROGRESS,
        events::DISPLAY,
        events::CONFIG,
    ] {
        let handle = app.clone();
        app.listen(event, move |_| {
            handle.state::<MqttService>().notify_changed();
            // Dieselben Ereignisse gehen an die UPnP-Abonnenten (E-47).
            handle.state::<UpnpService>().notify_changed();
        });
    }
}

/// Startet die drei Dauerläufer der App.
fn spawn_background_tasks(app: tauri::AppHandle) {
    let mut handles = Vec::new();

    // 1. Fällige Synchronisierungen (FA-28).
    let sync_app = app.clone();
    handles.push(tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(SYNC_TICK);
        // Seit E-43 wartet `run_sync` auf seine Quellen, statt bei einem
        // laufenden Abgleich sofort abzuweisen. Ein Lauf über tausende Bilder
        // dauert Minuten — mit dem voreingestellten `Burst` holte der Zeitgeber
        // danach jeden verpassten Takt sofort nach und riefe zehnmal
        // hintereinander auf, nur um zehnmal „nichts fällig" zu bekommen.
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        // Der erste Tick feuert sofort — beim Start soll einmal geprüft werden.
        while still_running() {
            ticker.tick().await;
            match commands::run_sync(&sync_app, None, true).await {
                Ok(reports) if !reports.is_empty() => {
                    log::info!("Hintergrund-Sync: {} Quelle(n)", reports.len());
                }
                Err(e) => log::warn!("Hintergrund-Sync: {e}"),
                _ => {}
            }
        }
    }));

    // 2. Zeitplan und Helligkeit (FA-52–54).
    let display_app = app.clone();
    handles.push(tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(DISPLAY_TICK);
        let mut last_schedule: Option<schedule::DisplayState> = None;
        let mut last_emitted: Option<schedule::DisplayState> = None;
        while still_running() {
            ticker.tick().await;
            // Der Takt laesst einen Heimnetz-Befehl verfallen, sobald der
            // Zeitplan umschaltet (FA-55, E-46), und liefert, was jetzt gilt.
            // Vorher verglich die Schleife nur gegen ihren eigenen Stand — der
            // Befehl war ihr unbekannt, und sie sendete nie wieder.
            let current = display_app
                .state::<AppState>()
                .tick_display(&mut last_schedule);
            if last_emitted != Some(current) {
                // Frontend und Displaybeleuchtung gemeinsam nachziehen (FA-53).
                // Ist die Smart-Home-Ansicht im Nachtmodus offen, bleibt ihre
                // temporäre Tageshelligkeit bis zum Schließen erhalten (E-79).
                let cfg = display_app.state::<AppState>().config_snapshot();
                let smart_home_open = display_app
                    .try_state::<smart_home::SmartHomeView>()
                    .is_some_and(|v| v.is_open());
                let hw_brightness =
                    smart_home::effective_brightness(&cfg.brightness, current, smart_home_open);
                brightness::apply(hw_brightness);
                let _ = display_app.emit(events::DISPLAY, current);
                last_emitted = Some(current);
            }
        }
    }));

    // 3. Cache-Index sichern.
    let flush_app = app.clone();
    handles.push(tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(FLUSH_TICK);
        while still_running() {
            ticker.tick().await;
            flush_app.state::<AppState>().flush();
        }
    }));

    if let Ok(mut guard) = app.state::<BackgroundTasks>().0.lock() {
        *guard = handles;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Das Abbruchsignal der Hintergrundschleifen.
    ///
    /// Was dieser Test leistet: er haelt fest, dass `still_running()` die Marke
    /// richtig herum liest. Ein verlorenes `!` waere sonst nicht zu sehen — die
    /// Schleifen liefen weiter wie zuvor, und der Absturz beim Beenden kaeme
    /// zurueck.
    ///
    /// Was er nicht leisten kann: den Abbruch der Aufgaben selbst. Dafuer
    /// braeuchte es eine laufende Tauri-App mit angemeldetem Zustand, und die
    /// gibt es in einem Unit-Test nicht. Der Beweis dafuer ist am Geraet
    /// gefuehrt worden — Beenden ueber Zurueck, danach leerer Absturzpuffer.
    ///
    /// Der Test ist der einzige, der die Marke anfasst, und setzt sie am Ende
    /// zurueck; sonst faerbte er andere Tests im selben Prozess ein.
    #[test]
    fn logzeile_traegt_zeit_stufe_und_ziel_e_45() {
        // Der Abriss eines Logs muss sich einem Ereignis zuordnen lassen —
        // dafuer steht die Zeit vorn, mit Versatz, und die Stufe zum Filtern.
        let zeile = log_line(
            "2026-09-02 20:39:51+0200",
            log::Level::Warn,
            "slowshow_lib::sync",
            &format_args!("'{}': {} Bilder", "USA", 6402),
        );
        assert_eq!(
            zeile,
            "2026-09-02 20:39:51+0200 [WARN] slowshow_lib::sync: 'USA': 6402 Bilder"
        );
    }

    /// Kein Fenster darf vor dem Zustand entstehen (E-54).
    ///
    /// Steht in `tauri.conf.json` bei einem Fenster kein `create: false`,
    /// legt Tauri es vor dem `setup`-Hook an, und der erste `get_config` aus
    /// der WebView trifft auf einen noch nicht angemeldeten `AppState`. Der
    /// Fehler zeigte sich am Geraet als dauerhaft schwarzer Schirm — und
    /// waere bei einem Aufraeumen der Konfiguration leicht wieder drin.
    #[test]
    fn fenster_entstehen_erst_nach_dem_zustand_e_54() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json"))
            .expect("tauri.conf.json lesbar");
        let windows = conf["app"]["windows"]
            .as_array()
            .expect("tauri.conf.json: app.windows ist eine Liste");
        assert!(!windows.is_empty(), "ohne Fenster gaebe es keine Anzeige");
        for window in windows {
            assert_eq!(
                window["create"],
                serde_json::Value::Bool(false),
                "Fenster {} wuerde vor `manage` entstehen",
                window["label"]
            );
        }
    }

    #[test]
    fn abbruchsignal_haelt_die_schleifen_an() {
        assert!(still_running(), "vor dem Beenden laufen die Schleifen");

        SHUTTING_DOWN.store(true, Ordering::Relaxed);
        assert!(!still_running(), "nach dem Beenden nicht mehr");

        SHUTTING_DOWN.store(false, Ordering::Relaxed);
        assert!(still_running(), "zurueckgesetzt fuer die uebrigen Tests");
    }
}
