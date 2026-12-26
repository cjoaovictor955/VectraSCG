//! Verificações do caminho de repouso e benchmark optativo sem Android.
use super::*;
use crate::{device::Launcher, image_io};
use std::hint::black_box;

fn reference_png(image: &egui::ColorImage) -> Vec<u8> {
    let pixels: Vec<u8> = image
        .pixels
        .iter()
        .flat_map(|pixel| pixel.to_array())
        .collect();
    let mut output = Vec::new();
    {
        let mut encoder =
            png::Encoder::new(&mut output, image.size[0] as u32, image.size[1] as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&pixels)
            .unwrap();
    }
    output
}

#[test]
fn borrowed_rgba_preview_is_byte_identical_to_the_previous_encoder() {
    let image = egui::ColorImage::new(
        [3, 1],
        vec![
            Color32::from_rgba_premultiplied(12, 25, 90, 128),
            Color32::TRANSPARENT,
            Color32::WHITE,
        ],
    );
    let bytes = image_io::encode_rgba(&image).unwrap();
    assert_eq!(bytes, reference_png(&image));
    image_io::validate_png(&bytes, &|| false).unwrap();
}

#[test]
fn idle_redraw_stops_but_cooldown_and_session_clock_still_have_deadlines() {
    let ctx = egui::Context::default();
    let tools = Tools {
        adb: None,
        scrcpy: None,
    };
    let mut app = VectraApp::create(&ctx, Bridge::with_tools(tools.clone()), tools);
    let now = Instant::now();
    app.scan_requested = None;
    assert_eq!(app.repaint_delay(now), None);
    app.scan_requested = Some(now - Duration::from_millis(1250));
    assert_eq!(app.repaint_delay(now), Some(Duration::from_millis(750)));
    assert_eq!(app.repaint_delay(now + Duration::from_millis(750)), None);
    app.busy = true;
    assert_eq!(app.repaint_delay(now), Some(Duration::from_millis(40)));
    app.busy = false;
    app.active = Some(Active {
        deadline: None,
        device: Device {
            serial: "TEST-ONLY".into(),
            model: "Estado local".into(),
            product: String::new(),
            state: DeviceState::Ready,
            transport: Transport::Usb,
        },
        read_only: true,
        since: now,
        input_mode: InputMode::Hid,
    });
    assert_eq!(
        app.repaint_delay(now + Duration::from_secs(5)),
        Some(Duration::from_secs(1))
    );
}

#[test]
fn setup_probe_errors_are_cached_and_disconnect_does_not_wait_forever() {
    let ctx = egui::Context::default();
    let tools = Tools {
        adb: None,
        scrcpy: None,
    };
    let mut app = VectraApp::create(&ctx, Bridge::with_tools(tools.clone()), tools);
    let (tx, rx) = std::sync::mpsc::channel();
    app.mcp_setup_probe = Some(rx);
    tx.send(Err("Pacote ausente de teste".into())).unwrap();
    app.poll_mcp(&ctx);
    assert!(app.mcp_setup_probe.is_none());
    assert_eq!(
        app.mcp_setup_info.as_ref().unwrap().as_ref().err().unwrap(),
        "Pacote ausente de teste"
    );
    let (tx, rx) = std::sync::mpsc::channel();
    app.mcp_setup_probe = Some(rx);
    drop(tx);
    app.poll_mcp(&ctx);
    assert!(app.mcp_setup_probe.is_none());
    assert!(
        app.mcp_setup_info
            .as_ref()
            .unwrap()
            .as_ref()
            .err()
            .unwrap()
            .contains("sem resposta")
    );
}

fn legacy_launcher_frame(entries: &[Launcher], query: &str) -> (usize, usize) {
    let filter = query.to_lowercase();
    let count = entries
        .iter()
        .filter(|app| app.component().to_lowercase().contains(&filter))
        .count();
    let filter = query.to_lowercase();
    let matches: Vec<_> = entries
        .iter()
        .filter(|app| app.component().to_lowercase().contains(&filter))
        .collect();
    black_box(&matches);
    (count, matches.len())
}

#[test]
#[ignore = "Benchmark release optativo, sem Android; execute somente measure_hot_paths com --ignored --nocapture"]
fn measure_hot_paths() {
    let mut report = Vec::new();
    for count in [300, 5000] {
        let entries: Vec<_> = (0..count)
            .map(|index| {
                Launcher::parse(&format!("com.exemplo.app{index}/.Activity{index}")).unwrap()
            })
            .collect();
        let mut list = LauncherList::default();
        list.replace(entries.clone());
        for query in ["", "app42"] {
            let expected = legacy_launcher_frame(&entries, query);
            assert_eq!(list.filtered(query).1.len(), expected.0);
            let mut before = Vec::new();
            let mut after = Vec::new();
            for _ in 0..9 {
                let started = Instant::now();
                for _ in 0..100 {
                    black_box(legacy_launcher_frame(black_box(&entries), black_box(query)));
                }
                before.push(started.elapsed().as_nanos() / 100);
                let started = Instant::now();
                for _ in 0..100 {
                    let count = list.filtered(black_box(query)).1.len();
                    let matches = list.filtered(black_box(query));
                    black_box((count, matches));
                }
                after.push(started.elapsed().as_nanos() / 100);
            }
            report.push(serde_json::json!({"kind":"unchanged_launcher_filter","entries":count,"query":query,"before_ns":before,"after_ns":after}));
        }
    }
    for size in [[1320, 880], [1920, 1080], [3840, 2160]] {
        let [width, height] = size;
        let image = egui::ColorImage::new(
            size,
            (0..width * height)
                .map(|index| {
                    Color32::from_rgb(((index % width) / 8) as u8, ((index / width) / 8) as u8, 48)
                })
                .collect(),
        );
        let expected = reference_png(&image);
        assert_eq!(expected, image_io::encode_rgba(&image).unwrap());
        let mut before = Vec::new();
        let mut after = Vec::new();
        for _ in 0..9 {
            let started = Instant::now();
            black_box(reference_png(black_box(&image)));
            before.push(started.elapsed().as_nanos());
            let started = Instant::now();
            black_box(image_io::encode_rgba(black_box(&image)).unwrap());
            after.push(started.elapsed().as_nanos());
        }
        report.push(serde_json::json!({"kind":"rgba_png","width":width,"height":height,"temporary_rgba_bytes_removed":width*height*4,"png_bytes":expected.len(),"before_ns":before,"after_ns":after}));
    }
    println!("VECTRA_PERFORMANCE {}", serde_json::Value::Array(report));
}
