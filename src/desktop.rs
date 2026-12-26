pub fn run(mcp: bool) -> eframe::Result {
    let workspace = if mcp {
        match crate::developer::from_args() {
            Ok(workspace) => Some(workspace),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(2);
            }
        }
    } else {
        None
    };
    let background = if let Some(workspace) = workspace {
        match crate::app::VectraApp::mcp_background(workspace) {
            Some(state) => Some(state),
            None => return Ok(()),
        }
    } else {
        None
    };
    const ICON_RGBA: &[u8] = include_bytes!("../assets/vectrascg-64.rgba");
    const _: () = assert!(ICON_RGBA.len() == 64 * 64 * 4);
    let icon = eframe::egui::IconData {
        rgba: ICON_RGBA.to_vec(),
        width: 64,
        height: 64,
    };
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(if mcp {
                "VectraSCG · Desenvolvedor MCP"
            } else {
                "VectraSCG · Seu Android, ao alcance"
            })
            .with_icon(icon)
            .with_active(!mcp)
            .with_inner_size([1320.0, 880.0])
            .with_min_inner_size([1080.0, 740.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "VectraSCG",
        options,
        Box::new(move |cc| {
            Ok(Box::new(if mcp {
                let (mut app, previous_ctx) = background.expect("estado MCP iniciado");
                cc.egui_ctx.set_style((*previous_ctx.style()).clone());
                app.attach_mcp_context(&cc.egui_ctx);
                app
            } else {
                crate::app::VectraApp::new(cc)
            }))
        }),
    )
}
