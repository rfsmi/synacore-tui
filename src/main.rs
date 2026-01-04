use color_eyre::eyre::{Context, bail};
use futures::StreamExt;
use itertools::Itertools;
use tokio::sync::oneshot;

use crossterm::event::{Event, EventStream, KeyCode, KeyEventKind};
use ratatui::{
    DefaultTerminal,
    buffer::Buffer,
    layout::{Constraint, HorizontalAlignment::Center, Layout, Rect},
    style::Style,
    text::Line,
    widgets::{self, Block, Paragraph, Row, Table, TableState, Widget, Wrap},
};

use crate::{
    vm::{Effect, Error, VM},
    vm_runner::Controller,
};

mod vm;
mod vm_runner;

#[derive(Debug)]
pub struct App {
    vm: Controller,
    event_stream: EventStream,
    last_state: VM,
    quit: bool,
    printed: String,
    recv_state: Option<oneshot::Receiver<VM>>,
}

impl App {
    async fn run(mut self, mut terminal: DefaultTerminal) -> color_eyre::Result<()> {
        while !self.quit {
            terminal.draw(|frame| {
                frame.render_widget(&self, frame.area());
            })?;
            tokio::select! {
                event = self.event_stream.next() => { match event {
                    Some(event) => self.handle_event(event?),
                    None => { bail!("terminal event stream closed"); },
                }},
                result = self.vm.results.recv() => { match result {
                    Some(result) => self.handle_result(result).await?,
                    None => { bail!("vm results channel closed"); },
                } },
                state = async { self.recv_state.as_mut().unwrap().await }, if self.recv_state.is_some() => {
                    self.recv_state = None;
                    self.last_state = state?;
                }
            };
        }
        Ok(())
    }

    async fn request_state(&mut self) -> color_eyre::Result<()> {
        if self.recv_state.is_some() {
            return Ok(());
        }
        let (tx, rx) = oneshot::channel();
        self.recv_state = Some(rx);
        let cmd = vm_runner::Cmd::State(tx);
        self.vm.cmds.send(cmd).await.wrap_err("Failed to send")
    }

    async fn handle_result(&mut self, result: Result<Effect, Error>) -> color_eyre::Result<()> {
        match result {
            Ok(Effect::Print(c)) => self.printed.push(c),
            Ok(Effect::Halt) => {
                self.printed.push_str(&format!("Halt!"));
                self.request_state().await?;
            }
            Err(Error::InvalidOperand(val)) => {
                self.printed.push_str(&format!("Invalid operand {val:X}!"));
                self.request_state().await?;
            }
            Err(Error::Unimplemented(op)) => {
                self.printed.push_str(&format!("Unimplemented {op:X}!"));
                self.request_state().await?;
            }
            Err(Error::IpOoB(ip)) => {
                self.printed.push_str(&format!("ip oob {ip}!"));
                self.request_state().await?;
            }
        }
        Ok(())
    }

    fn handle_event(&mut self, event: Event) {
        match event {
            Event::Key(key_event) if key_event.kind == KeyEventKind::Press => {
                match key_event.code {
                    KeyCode::Char('q') | KeyCode::Esc => self.quit = true,
                    _ => (),
                }
            }
            _ => (),
        }
    }
}

impl Widget for &App {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        let horizontal = Layout::horizontal([
            Constraint::Length(8),
            Constraint::Percentage(100),
            Constraint::Length(52),
        ]);
        let [info, instrs, console] = horizontal.areas(area);

        // Output
        Paragraph::new(self.printed.as_str())
            .wrap(Wrap::default())
            .block(Block::bordered().title("Output").title_alignment(Center))
            .render(console, buf);

        // Instrs
        let n_hor = (instrs.width / 5) as usize;
        let n = n_hor * instrs.height as usize;
        let start = (self.last_state.ip as i32 - n as i32 / 3).max(0) as usize;
        let start = start / n_hor * n_hor;
        let visible_instrs = self.last_state.rom[start..].iter().take(n as usize);
        let mut rows = Vec::new();
        for row in &visible_instrs.chunks(n_hor) {
            let row: Vec<_> = row.map(|v| format!("{v:X>04}")).collect();
            rows.push(Row::new(row));
        }
        let i = self.last_state.ip as usize - start;
        let mut state = TableState::new().with_selected_cell(Some((i / n_hor, i % n_hor)));
        let table = Table::new(rows, vec![Constraint::Length(4); n_hor])
            .cell_highlight_style(Style::new().red())
            .flex(ratatui::layout::Flex::Center)
            .block(Block::bordered().title("ROM").title_alignment(Center));
        widgets::StatefulWidget::render(table, instrs, buf, &mut state);

        let vertical = Layout::vertical([Constraint::Length(10), Constraint::Percentage(100)]);
        let [regs, stack] = vertical.areas(info);

        // Regs
        let mut rows = Vec::new();
        for (r, val) in self.last_state.regs.iter().enumerate() {
            rows.push(Row::new(vec![r.to_string(), format!("{val:>04X}")]));
        }
        Table::new(rows, [Constraint::Length(1), Constraint::Percentage(100)])
            .block(Block::bordered().title("Regs").title_alignment(Center))
            .render(regs, buf);

        // Stack
        let mut lines = Vec::new();
        let top = self.last_state.stack.iter().rev();
        for val in top.take(stack.height as usize - 2) {
            lines.push(Line::from(format!("{val:>04}")));
        }
        Paragraph::new(lines)
            .block(Block::bordered().title("Stack").title_alignment(Center))
            .render(stack, buf);
    }
}

const PROG: &'static [u8] = include_bytes!("../challenge.bin");

#[tokio::main]
async fn main() -> color_eyre::Result<()> {
    let vm = VM::new(PROG);
    let (runner, controller) = vm_runner::runner(vm.clone());
    let runner = tokio::spawn(runner.run());
    let app = App {
        vm: controller,
        last_state: vm,
        printed: String::new(),
        event_stream: EventStream::new(),
        quit: false,
        recv_state: None,
    };

    color_eyre::install()?;
    let terminal = ratatui::init();
    let result = app.run(terminal).await;
    ratatui::restore();
    result?;
    runner.await?;
    Ok(())
}
