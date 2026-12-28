//! The `papote:plugin/process` import: `spawn`, `run`, `program-status-of` and the older
//! `program-state-of` ([`crate::programs`]), and the methods of the `child` resource
//! ([`crate::child`]), kept in the store's resource table.
//!
//! A child lives in the table of the instance that spawned it: when the component drops it,
//! or the store goes (a trap or a timeout instantiates the component again), the child is
//! dropped, which kills its program's tree.

use std::time::Duration;

use wasmtime::component::Resource;

use crate::child::{Child, Ended, Output};
use crate::plugin::bindings::papote::plugin::process::{
    ExitStatus, Host, HostChild, ProgramState, ProgramStatus, Request, RunError, RunOutput,
};
use crate::state::State;

impl Host for State {
    async fn spawn(
        &mut self,
        request: Request,
    ) -> wasmtime::Result<Result<Resource<Child>, RunError>> {
        let (table, broker) = self.parts();
        let broker = broker.clone();
        match crate::programs::spawn(&broker, request).await {
            Ok(child) => Ok(Ok(table.push(child)?)),
            Err(e) => Ok(Err(e)),
        }
    }

    async fn run(
        &mut self,
        request: Request,
        stdin: Option<Vec<u8>>,
    ) -> wasmtime::Result<Result<RunOutput, RunError>> {
        let broker = self.parts().1.clone();
        Ok(crate::programs::run(&broker, request, stdin).await)
    }

    async fn program_state_of(&mut self, program: String) -> wasmtime::Result<ProgramState> {
        Ok(crate::programs::state_of(self.parts().1, &program))
    }

    async fn program_status_of(&mut self, program: String) -> wasmtime::Result<ProgramStatus> {
        Ok(crate::programs::status_of(self.parts().1, &program))
    }
}

impl HostChild for State {
    async fn write_stdin(
        &mut self,
        child: Resource<Child>,
        bytes: Vec<u8>,
    ) -> wasmtime::Result<Result<(), String>> {
        Ok(self.parts().0.get_mut(&child)?.write(&bytes).await)
    }

    async fn close_stdin(&mut self, child: Resource<Child>) -> wasmtime::Result<()> {
        self.parts().0.get_mut(&child)?.close_stdin();
        Ok(())
    }

    async fn read_stdout(
        &mut self,
        child: Resource<Child>,
        max: u32,
        wait_ms: u32,
    ) -> wasmtime::Result<Option<Vec<u8>>> {
        let wait = Duration::from_millis(u64::from(wait_ms));
        let child = self.parts().0.get_mut(&child)?;
        Ok(child.read(Output::Stdout, max, wait).await)
    }

    async fn read_stderr(
        &mut self,
        child: Resource<Child>,
        max: u32,
        wait_ms: u32,
    ) -> wasmtime::Result<Option<Vec<u8>>> {
        let wait = Duration::from_millis(u64::from(wait_ms));
        let child = self.parts().0.get_mut(&child)?;
        Ok(child.read(Output::Stderr, max, wait).await)
    }

    async fn wait(&mut self, child: Resource<Child>) -> wasmtime::Result<ExitStatus> {
        Ok(status(self.parts().0.get_mut(&child)?.wait().await))
    }

    async fn status(&mut self, child: Resource<Child>) -> wasmtime::Result<Option<ExitStatus>> {
        Ok(self.parts().0.get(&child)?.status().map(status))
    }

    async fn kill(&mut self, child: Resource<Child>) -> wasmtime::Result<ExitStatus> {
        Ok(status(self.parts().0.get_mut(&child)?.kill().await))
    }

    async fn drop(&mut self, child: Resource<Child>) -> wasmtime::Result<()> {
        // Dropping it signals the supervisor, which kills the tree if it still runs.
        self.parts().0.delete(child)?;
        Ok(())
    }
}

fn status(ended: Ended) -> ExitStatus {
    ExitStatus {
        exit_code: ended.exit_code,
        timed_out: ended.timed_out,
        killed: ended.killed,
    }
}
