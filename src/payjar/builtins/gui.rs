//! gui built-ins.
use crate::payjar::Value;

pub fn eval_gui_builtin(name: &str, args: Vec<Value>) -> Value {
    use std::sync::{Arc, Mutex, mpsc};

    struct AlertApp  { title: String, msg: String, done: bool }
    struct ConfirmApp{ msg: String, result: Option<bool> }
    struct PromptApp { msg: String, input: String, submitted: bool }
    struct NotifyApp { title: String, msg: String, start: std::time::Instant }

    impl eframe::App for AlertApp {
        fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.add_space(14.0); ui.vertical_centered(|ui| {
                    ui.heading(&self.title); ui.add_space(8.0); ui.label(&self.msg); ui.add_space(14.0);
                    if ui.button("  OK  ").clicked() { self.done = true; }
                });
            });
            if self.done { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
        }
    }
    impl eframe::App for ConfirmApp {
        fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.add_space(14.0); ui.vertical_centered(|ui| {
                    ui.label(&self.msg); ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if ui.button("  Cancel  ").clicked() { self.result = Some(false); }
                        if ui.button("    OK    ").clicked() { self.result = Some(true);  }
                    });
                });
            });
            if self.result.is_some() { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
        }
    }
    impl eframe::App for PromptApp {
        fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.add_space(12.0); ui.vertical_centered(|ui| {
                    ui.label(&self.msg); ui.add_space(8.0);
                    ui.text_edit_singleline(&mut self.input).request_focus();
                    ui.add_space(10.0);
                    if ui.button("  OK  ").clicked() || ctx.input(|i| i.key_pressed(egui::Key::Enter))
                    { self.submitted = true; }
                });
            });
            if self.submitted { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
        }
    }
    impl eframe::App for NotifyApp {
        fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(10.0); ui.heading(&self.title); ui.add_space(6.0); ui.label(&self.msg);
                    let s = (2.0 - self.start.elapsed().as_secs_f32()).max(0.0);
                    ui.add_space(8.0); ui.label(egui::RichText::new(format!("Closing in {:.0}s…", s)).weak());
                });
            });
            if self.start.elapsed().as_secs_f32() >= 2.0 { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
        }
    }

    fn spawn_wait(
        title: &str,
        size: [f32; 2],
        app: impl eframe::App + Send + 'static,
    ) {
        use crate::payjar::gui_channel::{GuiRequest, gui_send};
        let (done_tx, done_rx) = mpsc::channel::<()>();
        gui_send(GuiRequest {
            title: title.to_string(),
            size,
            app: Box::new(app),
            done_tx,
        });
        // Block the interpreter thread until main thread closes the window.
        let _ = done_rx.recv();
    }

    match name {
        "alert" | "msgbox" => {
            let (title, msg) = match args.len() {
                1 => ("Payjar".to_string(), args[0].to_string_repr()),
                2 => (args[0].to_string_repr(), args[1].to_string_repr()),
                _ => { crate::payjar::sdk::fail(format!("gui.{}() takes 1 or 2 args", name)); }
            };
            let t2=title.clone(); let m2=msg.clone();
            spawn_wait(&title, [360.0,180.0], AlertApp { title: t2, msg: m2, done: false });
            Value::Null
        }
        "confirm" => {
            need!(args,1);
            let msg = args[0].to_string_repr();
            let result: Arc<Mutex<bool>> = Arc::new(Mutex::new(false));
            let r2 = Arc::clone(&result);
            struct CW { inner: ConfirmApp, store: Arc<Mutex<bool>> }
            impl eframe::App for CW {
                fn update(&mut self, ctx: &egui::Context, f: &mut eframe::Frame) {
                    self.inner.update(ctx, f);
                    if let Some(r) = self.inner.result { *self.store.lock().unwrap() = r; }
                }
            }
            spawn_wait("Confirm", [360.0,160.0], CW { inner: ConfirmApp { msg, result: None }, store: r2 });
            Value::Int(if *result.lock().unwrap(){1}else{0})
        }
        "prompt" => {
            need!(args,1);
            let msg = args[0].to_string_repr();
            let result: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
            let r2 = Arc::clone(&result);
            struct PW { inner: PromptApp, store: Arc<Mutex<String>> }
            impl eframe::App for PW {
                fn update(&mut self, ctx: &egui::Context, f: &mut eframe::Frame) {
                    self.inner.update(ctx, f);
                    if self.inner.submitted { *self.store.lock().unwrap() = self.inner.input.clone(); }
                }
            }
            spawn_wait("Input", [380.0,160.0], PW { inner: PromptApp { msg, input: String::new(), submitted: false }, store: r2 });
            let final_input = result.lock().unwrap().clone();
            Value::Str(final_input)
        }
        "notify" => {
            let (title, msg) = match args.len() {
                1 => ("Payjar".to_string(), args[0].to_string_repr()),
                2 => (args[0].to_string_repr(), args[1].to_string_repr()),
                _ => { crate::payjar::sdk::fail(format!("gui.notify() takes 1 or 2 args")); }
            };
            let t2=title.clone(); let m2=msg.clone();
            spawn_wait(&title, [360.0,140.0], NotifyApp { title: t2, msg: m2, start: std::time::Instant::now() });
            Value::Null
        }
        _ => { crate::payjar::sdk::fail(format!("gui.{}() not found", name)); }
    }
}
