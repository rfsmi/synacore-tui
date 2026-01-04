use std::collections::VecDeque;

use tokio::sync::{
    mpsc::{
        Receiver, Sender, channel,
        error::{TryRecvError, TrySendError},
    },
    oneshot,
};

use crate::vm::{Effect, Error, VM};

pub struct Runner {
    vm: VM,
    paused: bool,
    cmds: Receiver<Cmd>,
    results: Sender<Result<Effect, Error>>,
}

#[derive(Debug)]
pub struct Controller {
    pub cmds: Sender<Cmd>,
    pub results: Receiver<Result<Effect, Error>>,
}

pub fn runner(vm: VM) -> (Runner, Controller) {
    let (tx1, rx1) = channel(1024);
    let (tx2, rx2) = channel(1024);
    let runner = Runner {
        vm,
        paused: false,
        cmds: rx1,
        results: tx2,
    };
    let controller = Controller {
        cmds: tx1,
        results: rx2,
    };
    (runner, controller)
}

pub enum Cmd {
    Run,
    Pause,
    State(oneshot::Sender<VM>),
}

impl Runner {
    async fn recv_cmd(&mut self, block: bool) -> Result<Option<Cmd>, ()> {
        if block {
            // Wait for the next cmd
            match self.cmds.recv().await {
                Some(cmd) => Ok(Some(cmd)),
                None => Err(()), // Disconnected
            }
        } else {
            // Quickly check if there's a cmd for us
            match self.cmds.try_recv() {
                Ok(cmd) => Ok(Some(cmd)),
                Err(TryRecvError::Empty) => Ok(None),
                Err(TryRecvError::Disconnected) => Err(()),
            }
        }
    }

    pub async fn run(mut self) {
        loop {
            let Ok(cmd) = self.recv_cmd(self.paused).await else {
                break;
            };

            match cmd {
                Some(Cmd::Run) => self.paused = false,
                Some(Cmd::Pause) => self.paused = true,
                Some(Cmd::State(reply)) => {
                    if reply.send(self.vm.clone()).is_err() {
                        break;
                    }
                }
                None => (),
            }

            // Run if we're not paused and we're not waiting to send a result
            if self.paused {
                continue;
            }

            let result = match self.vm.step() {
                Ok(Some(effect)) => Ok(effect),
                Err(error) => Err(error),
                Ok(None) => continue,
            };
            if let Ok(Effect::Halt) | Err(_) = result {
                self.paused = true;
            }
            if self.results.send(result).await.is_err() {
                break;
            }
        }
    }
}
