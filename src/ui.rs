use crate::{
    Raster,
    edit::{self, Action, Edit, Model},
    files,
    process::{self, Filters},
};
use eframe::egui::*;
use rfd::FileDialog;
use std::{
    path::PathBuf,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

const ACCENT: Color32 = Color32::from_rgb(102, 207, 238);
const DARK: Color32 = Color32::from_rgb(15, 18, 24);
const RGB: [Color32; 3] = [
    Color32::from_rgb(254, 114, 110),
    Color32::from_rgb(95, 210, 165),
    Color32::from_rgb(106, 165, 255),
];
#[derive(PartialEq, Default)]
enum Tool {
    #[default]
    Pan,
    Crop,
    Black,
    Sky,
}

struct View {
    base: Arc<Raster>,
    output: Arc<Raster>,
    original: TextureHandle,
    changed: TextureHandle,
    hist: [[u32; 256]; 3],
}
impl View {
    fn new(ctx: &Context, base: Arc<Raster>, output: Arc<Raster>) -> Self {
        let texture = |r: &Raster| {
            let max = ctx.input(|i| i.max_texture_side).min(4096) as u32;
            let small;
            let r = if r.width().max(r.height()) > max {
                let s = max as f64 / r.width().max(r.height()) as f64;
                small = image::imageops::thumbnail(
                    r,
                    ((r.width() as f64 * s) as u32).max(1),
                    ((r.height() as f64 * s) as u32).max(1),
                );
                &small
            } else {
                r
            };
            let pixels: Vec<_> = r.iter().map(|&v| ((v as u32 + 128) / 257) as u8).collect();
            ctx.load_texture(
                "Vorschau",
                ColorImage::from_rgb([r.width() as usize, r.height() as usize], &pixels),
                TextureOptions::LINEAR,
            )
        };
        let mut hist = [[0; 256]; 3];
        for p in output.pixels() {
            for c in 0..3 {
                hist[c][(p[c] >> 8) as usize] += 1;
            }
        }
        let original = texture(&base);
        let changed = if Arc::ptr_eq(&base, &output) {
            original.clone()
        } else {
            texture(&output)
        };
        Self {
            base,
            output,
            original,
            changed,
            hist,
        }
    }
}
pub struct Studio {
    source: Arc<Raster>,
    file: Option<PathBuf>,
    view: View,
    edit: Edit,
    previous: Vec<Edit>,
    next: Vec<Edit>,
    drag_undo: bool,
    pending: Option<Instant>,
    worker: Option<mpsc::Receiver<(Edit, View)>>,
    tab: usize,
    compare: usize,
    split: f32,
    zoom: f32,
    pan: Vec2,
    tool: Tool,
    crop: Option<[u32; 4]>,
    points: Vec<[u32; 2]>,
    curved: bool,
    angle: f32,
    channel: usize,
    selected: Option<usize>,
    message: String,
    failed: Option<String>,
}
fn profile() -> anyhow::Result<PathBuf> {
    let d = directories::ProjectDirs::from("io", "AstroWerk", "AstroWerk")
        .ok_or_else(|| anyhow::anyhow!("Kein Profilordner"))?;
    std::fs::create_dir_all(d.config_dir())?;
    Ok(d.config_dir().join("filters.json"))
}
fn slider<T: emath::Numeric>(
    ui: &mut Ui,
    name: &str,
    v: &mut T,
    range: std::ops::RangeInclusive<T>,
) {
    ui.horizontal(|ui| {
        ui.add_sized([105., 20.], Label::new(name).halign(Align::Min));
        ui.spacing_mut().slider_width = 136.;
        ui.add(Slider::new(v, range).max_decimals(if T::INTEGRAL { 0 } else { 2 }));
    });
}
fn title(ui: &mut Ui, t: &str) {
    ui.add_space(7.);
    ui.label(RichText::new(t).size(15.).strong());
    ui.add_space(3.);
}
fn button(ui: &mut Ui, text: &str, enabled: bool) -> bool {
    ui.add_enabled(enabled, Button::new(text)).clicked()
}
impl Studio {
    pub fn new(ctx: &Context) -> Self {
        let mut style = (*ctx.style()).clone();
        style.visuals = Visuals::dark();
        style.visuals.panel_fill = Color32::from_rgb(28, 32, 40);
        style.visuals.selection.bg_fill = Color32::from_rgb(34, 101, 132);
        style.visuals.widgets.active.bg_fill = Color32::from_rgb(35, 119, 150);
        style.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(45, 51, 62);
        style.visuals.override_text_color = Some(Color32::from_rgb(225, 232, 241));
        style.spacing.item_spacing = vec2(6., 6.);
        style.spacing.button_padding = vec2(9., 6.);
        ctx.set_style(style);
        let r = Arc::new(
            image::load_from_memory(include_bytes!("../assets/jupiter.jpg"))
                .unwrap()
                .into_rgb16(),
        );
        let mut s = Self {
            view: View::new(ctx, r.clone(), r.clone()),
            source: r,
            file: None,
            edit: Edit::default(),
            previous: vec![],
            next: vec![],
            drag_undo: false,
            pending: None,
            worker: None,
            tab: 1,
            compare: 0,
            split: 0.5,
            zoom: 0.,
            pan: Vec2::ZERO,
            tool: Tool::Pan,
            crop: None,
            points: vec![],
            curved: false,
            angle: 0.,
            channel: 0,
            selected: None,
            message: String::new(),
            failed: None,
        };
        if let Some(p) = std::env::args_os().nth(1) {
            s.open(ctx, p.into());
        }
        s
    }
    fn reset_tool(&mut self) {
        self.tool = Tool::Pan;
        self.points.clear();
        self.crop = None;
        self.selected = None;
    }
    fn open(&mut self, ctx: &Context, path: PathBuf) {
        if self.file.is_some()
            && self.edit != Edit::default()
            && rfd::MessageDialog::new()
                .set_title("AstroWerk")
                .set_description("Beim Bildwechsel gehen aktuelle Einstellungen verloren. Weiter?")
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                != rfd::MessageDialogResult::Yes
        {
            return;
        }
        match files::open(&path) {
            Ok(r) => {
                self.file = Some(path);
                self.source = Arc::new(r);
                self.view = View::new(ctx, self.source.clone(), self.source.clone());
                self.edit = Edit::default();
                self.previous.clear();
                self.next.clear();
                self.zoom = 0.;
                self.pan = Vec2::ZERO;
                self.compare = 0;
                self.message.clear();
                self.reset_tool();
            }
            Err(e) => self.failed = Some(format!("{e:#}")),
        }
    }
    fn save(&mut self) {
        let name = self
            .file
            .as_ref()
            .and_then(|p| p.file_stem())
            .and_then(|v| v.to_str())
            .unwrap_or("Jupiter");
        let dialog = FileDialog::new()
            .set_title("Bearbeitetes Bild speichern")
            .set_file_name(format!("{name}-bearbeitet.tif"))
            .add_filter("TIFF, PNG, FITS (16 Bit) oder JPEG (8 Bit)", files::TYPES);
        if let Some(mut p) = dialog.save_file() {
            if p.extension().is_none() {
                p.set_extension("tif");
            }
            if p.exists()
                && self
                    .file
                    .as_ref()
                    .is_some_and(|src| src.canonicalize().ok() == p.canonicalize().ok())
            {
                self.failed = Some("Für den Export bitte einen neuen Namen wählen.".into());
                return;
            }
            match files::save(&p, &self.view.output) {
                Ok(_) => {
                    self.message =
                        format!("Gespeichert · {}", p.file_name().unwrap().to_string_lossy())
                }
                Err(e) => self.failed = Some(e.to_string()),
            }
        }
    }
    fn ready(&self) -> bool {
        self.pending.is_none() && self.worker.is_none()
    }
    fn schedule(&mut self, ctx: &Context) {
        self.pending = Some(Instant::now());
        self.message.clear();
        if self.compare == 1 {
            self.compare = 0
        }
        ctx.request_repaint_after(Duration::from_millis(70));
    }
    fn poll(&mut self, ctx: &Context) {
        if let Some(rx) = &self.worker {
            match rx.try_recv() {
                Ok((e, view)) => {
                    if e == self.edit {
                        self.view = view;
                        self.pending = None;
                    }
                    self.worker = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.failed = Some("Verarbeitung abgebrochen".into());
                    self.worker = None;
                    self.pending = None;
                    self.edit = Edit::default();
                    self.view = View::new(ctx, self.source.clone(), self.source.clone());
                }
                _ => {
                    ctx.request_repaint_after(Duration::from_millis(80));
                    return;
                }
            }
        }
        if let Some(t) = self.pending {
            if t.elapsed() < Duration::from_millis(60) {
                ctx.request_repaint_after(Duration::from_millis(65));
                return;
            }
            let (tx, rx) = mpsc::channel();
            self.worker = Some(rx);
            ctx.request_repaint_after(Duration::from_millis(100));
            self.pending = None;
            let source = self.source.clone();
            let e = self.edit.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let base = e.frame(&source, false);
                let corrected = if e.ops.iter().any(|a| matches!(a, Action::Sky(_))) {
                    e.frame(&source, true)
                } else {
                    base.clone()
                };
                let output = if e.filters == Filters::default() {
                    corrected
                } else {
                    Arc::new(process::render(&corrected, &e.filters))
                };
                let view = View::new(&ctx, base, output);
                let _ = tx.send((e, view));
                ctx.request_repaint();
            });
        }
    }
    fn top(&mut self, ctx: &Context) {
        let ready = self.ready();
        let hot = |key| {
            ctx.input(|i| i.modifiers.command && i.key_pressed(key)) && !ctx.wants_keyboard_input()
        };
        let mut opened = false;
        TopBottomPanel::top("top")
            .exact_height(50.)
            .show(ctx, |ui| {
                ui.add_space(7.);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("AstroWerk").size(21.).strong().color(ACCENT));
                    ui.separator();
                    if (button(ui, "Öffnen …", ready) || hot(Key::O))
                        && ready
                        && let Some(path) = FileDialog::new()
                            .add_filter("Astrobild", files::TYPES)
                            .pick_file()
                    {
                        self.open(ctx, path);
                        opened = true;
                    }
                    let redo = ctx.input(|i| i.modifiers.shift);
                    if (button(ui, "Rückgängig", !self.previous.is_empty()) || hot(Key::Z) && !redo)
                        && let Some(s) = self.previous.pop()
                    {
                        self.next.push(std::mem::replace(&mut self.edit, s));
                        self.reset_tool();
                        self.schedule(ctx);
                    }
                    if (button(ui, "Wiederholen", !self.next.is_empty()) || hot(Key::Z) && redo)
                        && let Some(s) = self.next.pop()
                    {
                        self.previous.push(std::mem::replace(&mut self.edit, s));
                        self.reset_tool();
                        self.schedule(ctx);
                    }
                    ui.separator();
                    for (i, t) in ["Bearbeitet", "Original", "Vergleich"].iter().enumerate() {
                        ui.selectable_value(&mut self.compare, i, *t);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if (button(ui, "Exportieren …", self.ready()) || hot(Key::S))
                            && self.ready()
                            && !opened
                        {
                            self.save();
                        }
                        if !self.ready() {
                            ui.spinner();
                        }
                    });
                });
                ui.add_space(7.);
            });
        if hot(Key::D) {
            self.compare = if self.compare == 2 { 0 } else { 2 };
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.reset_tool();
        }
        if self.ready()
            && let Some(p) = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()))
        {
            self.open(ctx, p);
        }
    }
    fn histogram(&self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.strong("Histogramm");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.small("RGB   ·   LOG");
            });
        });
        let (r, p) = ui.allocate_painter(vec2(ui.available_width(), 80.), Sense::hover());
        let rect = r.rect;
        p.rect_filled(rect, 6., DARK);
        let max = (*self.view.hist.iter().flatten().max().unwrap() as f32).ln_1p();
        for (c, color) in RGB.iter().enumerate() {
            let mut last = None;
            for (i, &n) in self.view.hist[c].iter().enumerate() {
                let x = rect.left() + i as f32 / 255. * rect.width();
                let pt = pos2(x, rect.bottom() - (n as f32).ln_1p() / max * rect.height());
                p.line_segment(
                    [pt, pos2(x, rect.bottom())],
                    (1.6, color.gamma_multiply(0.28)),
                );
                if let Some(prev) = last {
                    p.line_segment([prev, pt], (1., *color));
                }
                last = Some(pt);
            }
        }
    }
    fn sidebar(&mut self, ui: &mut Ui) {
        self.histogram(ui);
        ui.add_space(5.);
        ui.horizontal(|ui| {
            for (i, t) in ["Bild", "Schärfen", "Tonwerte", "Kurven", "Farbe"]
                .iter()
                .enumerate()
            {
                if ui.selectable_value(&mut self.tab, i, *t).changed() {
                    self.reset_tool();
                }
            }
        });
        ui.separator();
        ScrollArea::vertical().id_salt(self.tab).max_height((ui.available_height()-84.).max(200.)).auto_shrink([false,false]).show(ui,|ui|{
            let f=&mut self.edit.filters;
            match self.tab{
                0=>self.framing(ui),
                1=>{
                    title(ui,"Wavelets");
                    for (i,v) in f.bands.iter_mut().enumerate(){slider(ui,&format!("{} px",1<<i),v,-100.0..=300.0);}
                    slider(ui,"Schwelle %",&mut f.threshold,0.0..=5.);
                    ui.separator();title(ui,"Deconvolution");
                    slider(ui,"Iterationen",&mut f.iterations,0..=30);
                    slider(ui,"Sigma · px",&mut f.sigma,0.4..=4.);
                    slider(ui,"Stärke %",&mut f.blend,0.0..=100.);
                    ui.small("Richardson–Lucy mit Gauß-PSF. Bei 0 Iterationen ist die Deconvolution ausgeschaltet.");
                }
                2=>{
                    title(ui,"Tonwerte");
                    if ui.selectable_label(self.tool==Tool::Black,"Schwarzpunkt im Bild messen").clicked(){self.tool=if self.tool==Tool::Black{Tool::Pan}else{Tool::Black};}
                    slider(ui,"Schwarz · 16 Bit",&mut f.black,0.0..=f.white-1.);
                    slider(ui,"Weiß · 16 Bit",&mut f.white,f.black+1.0..=65535.);
                    if ui.button("Automatische Tonwerte").clicked(){
                        let mut hist=vec![0usize;65536];
                        for p in self.view.base.pixels(){hist[*p.0.iter().max().unwrap()as usize]+=1;}
                        let drop=self.view.base.len()/30000;
                        let mut sum=0;let lo=hist.iter().position(|v|{sum+=v;sum>drop}).unwrap_or(0);
                        sum=0;let hi=hist.iter().rposition(|v|{sum+=v;sum>drop}).unwrap_or(65535);
                        if hi>lo{f.black=lo as f32;f.white=hi as f32;}
                    }
                    slider(ui,"Gamma",&mut f.gamma,0.1..=4.);
                    slider(ui,"Belichtung EV",&mut f.exposure,-4.0..=4.);
                    slider(ui,"Kontrast",&mut f.contrast,-100.0..=100.);
                    slider(ui,"Asinh",&mut f.stretch,0.0..=100.);
                    ui.separator();title(ui,"HDR · Einzelbild");
                    slider(ui,"Stärke %",&mut f.hdr,0.0..=100.);
                    slider(ui,"Radius · px",&mut f.radius,1..=256);
                    slider(ui,"Zielwert %",&mut f.pivot,1.0..=100.);
                }
                3=>self.curves(ui),
                _=>{
                    title(ui,"Farbe");
                    slider(ui,"Sättigung %",&mut f.saturation,0.0..=250.);
                    slider(ui,"Wärme",&mut f.warmth,-100.0..=100.);
                    if ui.button("Schwarzweiß").clicked(){f.saturation=0.;}
                    title(ui,"RGB-Balance");
                    for (i,t) in ["Rot %","Grün %","Blau %"].iter().enumerate(){slider(ui,t,&mut f.rgb[i],0.0..=200.);}
                    title(ui,"RGB ausrichten");
                    for (i,t) in ["Rot · X","Rot · Y","Blau · X","Blau · Y"].iter().enumerate(){slider(ui,t,&mut f.shift[i],-10.0..=10.);}
                    ui.small("Versatz in Pixeln relativ zu Grün. Positive Werte verschieben nach rechts und unten.");
                }
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Planet").clicked() {
                self.edit.filters = Filters::planet();
            }
            if ui.button("Mond").clicked() {
                self.edit.filters = Filters::moon();
            }
            if ui.button("Alles zurücksetzen").clicked() {
                self.edit = Edit::default();
                self.reset_tool();
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Vorgabe sichern").clicked() {
                match profile().and_then(|p| {
                    Ok(std::fs::write(
                        p,
                        serde_json::to_vec_pretty(&self.edit.filters)?,
                    )?)
                }) {
                    Ok(()) => self.message = "Vorgabe gespeichert".into(),
                    Err(e) => self.failed = Some(e.to_string()),
                }
            }
            if ui.button("Vorgabe laden").clicked() {
                match profile()
                    .and_then(|p| Ok(serde_json::from_slice::<Filters>(&std::fs::read(p)?)?))
                {
                    Ok(f) if f.valid() => self.edit.filters = f,
                    _ => self.failed = Some("Keine gültige Vorgabe gefunden.".into()),
                }
            }
        });
    }
}
impl Studio {
    fn framing(&mut self, ui: &mut Ui) {
        let ready = self.ready();
        let (w, h) = self.view.base.dimensions();
        title(ui, "Bildausschnitt");
        ui.add_enabled_ui(ready, |ui| {
            if self.tool == Tool::Crop {
                ui.label("Ein Rechteck im Bild aufziehen.");
                if let Some([x, y, width, height]) = &mut self.crop {
                    ui.horizontal(|ui| {
                        ui.label("X");
                        ui.add(DragValue::new(x).range(0..=w - *width));
                        ui.label("Y");
                        ui.add(DragValue::new(y).range(0..=h - *height));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Breite");
                        ui.add(DragValue::new(width).range(1..=w - *x));
                        ui.label("Höhe");
                        ui.add(DragValue::new(height).range(1..=h - *y));
                    });
                }
                ui.horizontal(|ui| {
                    if button(ui, "Anwenden", self.crop.is_some())
                        && let Some(b) = self.crop
                    {
                        self.edit.ops.push(Action::Crop(b));
                        self.reset_tool();
                    }
                    if ui.button("Abbrechen").clicked() {
                        self.reset_tool();
                    }
                });
            } else {
                if ui.button("Zuschneiden …").clicked() {
                    self.reset_tool();
                    self.tool = Tool::Crop;
                    self.compare = 0;
                }
                ui.horizontal(|ui| {
                    if ui.button("90° links").clicked() {
                        self.edit.ops.push(Action::Left);
                    }
                    if ui.button("90° rechts").clicked() {
                        self.edit.ops.push(Action::Right);
                    }
                });
                ui.horizontal(|ui| {
                    if ui
                        .button("Links / rechts")
                        .on_hover_text("Horizontal spiegeln")
                        .clicked()
                    {
                        self.edit.ops.push(Action::Horizontal);
                    }
                    if ui
                        .button("Oben / unten")
                        .on_hover_text("Vertikal spiegeln")
                        .clicked()
                    {
                        self.edit.ops.push(Action::Vertical);
                    }
                });
                ui.horizontal(|ui| {
                    ui.add(
                        DragValue::new(&mut self.angle)
                            .speed(0.1)
                            .range(-180.0..=180.)
                            .suffix("°"),
                    );
                    if ui.button("Drehen").clicked() {
                        self.edit.ops.push(match self.angle {
                            90. => Action::Right,
                            -90. => Action::Left,
                            v => Action::Angle(v),
                        });
                        self.angle = 0.;
                    }
                });
            }
        });
        ui.separator();
        title(ui, "Hintergrundgradient");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.curved, false, "Linear");
            ui.selectable_value(&mut self.curved, true, "Quadratisch");
        });
        ui.horizontal(|ui| {
            let marks = self.tool == Tool::Sky;
            let auto = button(ui, "Automatisch", ready && !marks);
            let manual = if marks {
                button(
                    ui,
                    "Anwenden",
                    ready && self.points.len() >= if self.curved { 6 } else { 3 },
                )
            } else {
                if button(ui, "Messpunkte setzen", ready) {
                    self.reset_tool();
                    self.tool = Tool::Sky;
                    self.compare = 0;
                }
                false
            };
            if auto || manual {
                match Model::fit(
                    &self.view.base,
                    if manual { Some(&self.points) } else { None },
                    self.curved,
                ) {
                    Ok(m) => {
                        self.edit.ops.retain(|a| !matches!(a, Action::Sky(_)));
                        self.edit.ops.push(Action::Sky(m));
                        self.reset_tool();
                    }
                    Err(e) => self.failed = Some(e.to_string()),
                }
            }
        });
        if self.tool == Tool::Sky {
            ui.label(format!(
                "{} Punkte · mindestens {} verteilen",
                self.points.len(),
                if self.curved { 6 } else { 3 }
            ));
            if ui.button("Abbrechen").clicked() {
                self.reset_tool();
            }
        }
        if let Some(Action::Sky(m)) = self
            .edit
            .ops
            .iter_mut()
            .find(|a| matches!(a, Action::Sky(_)))
        {
            ui.label(format!("Modell aus {} Punkten", m.count));
            slider(ui, "Stärke %", &mut m.strength, 0.0..=100.);
            if ui.button("Korrektur entfernen").clicked() {
                self.edit.ops.retain(|a| !matches!(a, Action::Sky(_)));
            }
        }
        ui.small("Nur freien Himmel markieren. Große Nebel oder der Mond können die Automatik verfälschen.");
    }
    fn curves(&mut self, ui: &mut Ui) {
        title(ui, "Gradationskurven");
        ui.horizontal(|ui| {
            for (i, name) in ["RGB", "Rot", "Grün", "Blau"].into_iter().enumerate() {
                if ui.selectable_value(&mut self.channel, i, name).changed() {
                    self.selected = None;
                }
            }
        });
        let c = &mut self.edit.filters.curves[self.channel];
        let (resp, p) =
            ui.allocate_painter(vec2(ui.available_width(), 250.), Sense::click_and_drag());
        let r = resp.rect.shrink(7.);
        p.rect_filled(resp.rect, 6., DARK);
        let point = |[x, y]: [f32; 2]| pos2(r.left() + x * r.width(), r.bottom() - y * r.height());
        for v in [0., 0.25, 0.5, 0.75, 1.] {
            p.line_segment(
                [point([0., v]), point([1., v])],
                (1., Color32::from_gray(60)),
            );
            p.line_segment(
                [point([v, 0.]), point([v, 1.])],
                (1., Color32::from_gray(60)),
            );
        }
        let norm = |p: Pos2| {
            [
                ((p.x - r.left()) / r.width()).clamp(0., 1.),
                ((r.bottom() - p.y) / r.height()).clamp(0., 1.),
            ]
        };
        if (resp.clicked() || resp.drag_started())
            && let Some(pos) = resp.interact_pointer_pos()
        {
            let pointer = ui.input(|i| i.pointer.press_origin()).unwrap_or(pos);
            let [x, y] = norm(pointer);
            self.selected = c
                .iter()
                .position(|&k| point(k).distance(pointer) < 10. || (k[0] - x).abs() < 0.003);
            if self.selected.is_none() && c.len() < 32 {
                let i = c.partition_point(|k| k[0] < x);
                c.insert(i, [x, y]);
                self.selected = Some(i);
            }
        }
        if let Some(i) = self.selected
            && i < c.len()
            && resp.dragged()
            && let Some(pos) = resp.interact_pointer_pos()
        {
            let [x, y] = norm(pos);
            if i > 0 && i + 1 < c.len() {
                c[i][0] = x.max(c[i - 1][0] + 0.001).min(c[i + 1][0] - 0.001);
            }
            c[i][1] = y;
        }
        let color = [ACCENT, RGB[0], RGB[1], RGB[2]][self.channel];
        p.add(Shape::line(
            process::curve_values(c, 256)
                .into_iter()
                .enumerate()
                .map(|(i, y)| point([i as f32 / 256., y]))
                .collect(),
            (2., color),
        ));
        for (i, &k) in c.iter().enumerate() {
            p.circle_filled(
                point(k),
                4.,
                if self.selected == Some(i) {
                    color
                } else {
                    Color32::WHITE
                },
            );
        }
        if let Some(i) = self.selected
            && i < c.len()
        {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{} → {}",
                    process::sample(c[i][0]),
                    process::sample(c[i][1])
                ));
                if button(ui, "Punkt löschen", i > 0 && i + 1 < c.len()) {
                    c.remove(i);
                    self.selected = None;
                }
            });
        }
        ui.horizontal(|ui| {
            if ui.button("Linear").clicked() {
                *c = process::linear();
                self.selected = None;
            }
            if ui.button("S-Kurve").clicked() {
                *c = vec![[0., 0.], [0.25, 0.18], [0.75, 0.82], [1., 1.]];
                self.selected = None;
            }
            if ui.button("Tiefen anheben").clicked() {
                *c = vec![[0., 0.], [0.15, 0.29], [0.6, 0.68], [1., 1.]];
                self.selected = None;
            }
        });
        ui.small("Klicken setzt einen Punkt. Nach oben ziehen hellt auf.");
    }
    fn canvas(&mut self, ui: &mut Ui) {
        let (resp, p) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let bounds = resp.rect;
        let (w, h) = self.view.output.dimensions();
        let dims = vec2(w as f32, h as f32);
        let fit = (bounds.width() / dims.x).min(bounds.height() / dims.y);
        let scale = if self.zoom == 0. {
            fit
        } else {
            self.zoom / ui.ctx().pixels_per_point()
        };
        let size = dims * scale;
        let lim = ((size - bounds.size()) * 0.5).max(Vec2::ZERO);
        self.pan = self.pan.clamp(-lim, lim);
        let r = Rect::from_center_size(bounds.center() + self.pan, size);
        let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
        p.image(
            if self.compare == 1 {
                self.view.original.id()
            } else {
                self.view.changed.id()
            },
            r,
            uv,
            Color32::WHITE,
        );
        if self.compare == 2 {
            let x = bounds.left() + self.split * bounds.width();
            p.with_clip_rect(Rect::from_min_max(bounds.min, pos2(x, bounds.bottom())))
                .image(self.view.original.id(), r, uv, Color32::WHITE);
            p.line_segment(
                [pos2(x, bounds.top()), pos2(x, bounds.bottom())],
                (1., Color32::WHITE),
            );
            p.circle_filled(pos2(x, bounds.center().y), 6., ACCENT);
        }
        if resp.hovered() {
            let wheel = ui.input(|i| i.smooth_scroll_delta.y);
            let factor = ui.input(|i| i.zoom_delta()) * (wheel / 400.).exp();
            if factor != 1. {
                self.zoom = (scale * ui.ctx().pixels_per_point() * factor).clamp(0.02, 16.);
            }
        }
        let pixel = |pos: Pos2| {
            let v = (pos - r.min) / scale;
            [(v.x as u32).min(w - 1), (v.y as u32).min(h - 1)]
        };
        let screen = |[x, y]: [u32; 2]| r.min + vec2(x as f32, y as f32) * scale;
        if let Some(pos) = resp.interact_pointer_pos() {
            if resp.dragged() {
                if self.tool == Tool::Crop && self.ready() {
                    let [x, y] = pixel(ui.input(|i| i.pointer.press_origin()).unwrap_or(pos));
                    let [a, b] = pixel(pos);
                    self.crop = Some([x.min(a), y.min(b), x.abs_diff(a) + 1, y.abs_diff(b) + 1]);
                } else if self.compare == 2 {
                    self.split = ((pos.x - bounds.left()) / bounds.width()).clamp(0., 1.);
                } else {
                    self.pan += resp.drag_delta();
                }
            }
            if resp.double_clicked() && self.tool == Tool::Pan {
                self.zoom = if self.zoom == 0. { 1. } else { 0. };
                self.pan = Vec2::ZERO;
            }
            if resp.clicked() && r.contains(pos) && self.ready() {
                let at = pixel(pos);
                match self.tool {
                    Tool::Black => {
                        let v = edit::black(&self.view.base, at);
                        if v < self.edit.filters.white {
                            self.edit.filters.black = v;
                        } else {
                            self.message = "Bitte dunklere Stelle wählen".into();
                        }
                        self.reset_tool();
                    }
                    Tool::Sky => {
                        if let Some(i) = self
                            .points
                            .iter()
                            .position(|&v| screen(v).distance(pos) < 9.)
                        {
                            self.points.remove(i);
                        } else if self.points.len() < 128 {
                            self.points.push(at);
                        }
                    }
                    _ => {}
                }
            }
        }
        if self.tool != Tool::Pan {
            resp.on_hover_cursor(CursorIcon::Crosshair);
        }
        for &v in &self.points {
            p.circle_stroke(screen(v), 6., (2., ACCENT));
        }
        if let Some([x, y, w, h]) = self.crop {
            let box_rect = Rect::from_min_max(screen([x, y]), screen([x + w, y + h]));
            p.rect_stroke(box_rect, 0., (1.5, ACCENT), StrokeKind::Inside);
            p.text(
                box_rect.min,
                Align2::LEFT_BOTTOM,
                format!("{w} × {h}"),
                FontId::proportional(14.),
                ACCENT,
            );
        }
    }
}
impl eframe::App for Studio {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.poll(ctx);
        self.top(ctx);
        let old = self.edit.clone();
        TopBottomPanel::bottom("status")
            .exact_height(38.)
            .show(ctx, |ui| {
                ui.add_space(3.);
                ui.horizontal(|ui| {
                    ui.label(
                        self.file
                            .as_ref()
                            .and_then(|p| p.file_name())
                            .and_then(|s| s.to_str())
                            .unwrap_or("Jupiter · Simulation"),
                    );
                    ui.separator();
                    ui.label(format!(
                        "{} × {} px",
                        self.view.output.width(),
                        self.view.output.height()
                    ));
                    ui.colored_label(
                        ACCENT,
                        if !self.ready() {
                            "Berechne …"
                        } else {
                            match self.tool {
                                Tool::Black => "Schwarzpunkt anklicken",
                                Tool::Sky => "Freien Himmel markieren",
                                Tool::Crop => "Rechteck aufziehen",
                                _ => &self.message,
                            }
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Einpassen").clicked() {
                            self.zoom = 0.;
                            self.pan = Vec2::ZERO;
                        }
                        if ui.button("100 %").clicked() {
                            self.zoom = 1.;
                        }
                        if self.zoom > 0. {
                            ui.label(format!("{:.0} %", self.zoom * 100.));
                        }
                    });
                });
                ui.add_space(3.);
            });
        SidePanel::right("edit")
            .exact_width(364.)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(ctx.style().visuals.panel_fill)
                    .inner_margin(14),
            )
            .show(ctx, |ui| self.sidebar(ui));
        CentralPanel::default()
            .frame(Frame::new().fill(Color32::from_rgb(3, 5, 8)))
            .show(ctx, |ui| self.canvas(ui));
        if old != self.edit {
            if old.ops != self.edit.ops && self.tool != Tool::Pan {
                self.reset_tool();
            }
            if self.compare == 1 {
                self.compare = 0;
            }
            if self.edit.ops.len() != old.ops.len() {
                self.pan = Vec2::ZERO;
                self.zoom = 0.;
            }
            if !self.drag_undo {
                self.previous.push(old);
                if self.previous.len() > 100 {
                    self.previous.remove(0);
                }
            }
            self.next.clear();
            self.drag_undo = ctx.input(|i| i.pointer.primary_down());
            self.schedule(ctx);
        }
        if !ctx.input(|i| i.pointer.primary_down()) {
            self.drag_undo = false;
        }
        if let Some(error) = self.failed.clone() {
            Window::new("AstroWerk")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(error);
                    if ui.button("OK").clicked() {
                        self.failed = None;
                    }
                });
        }
    }
}
