use super::gliner_ffn_hidden_size;
use candle_core::{IndexOp, Module, Tensor};
use candle_nn::rnn::Direction;
use candle_nn::{LSTM, LSTMConfig, RNN, VarBuilder};

#[derive(Debug)]
pub(super) struct TokenProjectionLayer {
    projection: Option<candle_nn::Linear>,
}

impl TokenProjectionLayer {
    pub(super) fn load(
        vb: VarBuilder,
        input_dim: usize,
        output_dim: usize,
    ) -> candle_core::Result<Self> {
        let projection = if input_dim == output_dim {
            match candle_nn::linear(input_dim, output_dim, vb.pp("projection")) {
                Ok(linear) => Some(linear),
                Err(candle_core::Error::CannotFindTensor { .. }) => None,
                Err(err) => return Err(err),
            }
        } else {
            Some(candle_nn::linear(
                input_dim,
                output_dim,
                vb.pp("projection"),
            )?)
        };

        Ok(Self { projection })
    }

    pub(super) fn forward(&self, xs: &Tensor) -> candle_core::Result<Tensor> {
        match &self.projection {
            Some(projection) => projection.forward(xs),
            None => Ok(xs.clone()),
        }
    }
}

#[derive(Debug)]
pub(super) struct BiLstmLayer {
    forward: LSTM,
    backward: LSTM,
}

impl BiLstmLayer {
    pub(super) fn load(
        vb: VarBuilder,
        input_dim: usize,
        hidden_dim: usize,
    ) -> candle_core::Result<Self> {
        if hidden_dim == 0 || !hidden_dim.is_multiple_of(2) {
            return Err(candle_core::Error::Msg(
                "GLiNER rnn hidden size must be a positive even number".to_string(),
            ));
        }

        let forward = candle_nn::lstm(
            input_dim,
            hidden_dim,
            LSTMConfig {
                direction: Direction::Forward,
                ..Default::default()
            },
            vb.pp("lstm"),
        )?;
        let backward = candle_nn::lstm(
            input_dim,
            hidden_dim,
            LSTMConfig {
                direction: Direction::Backward,
                ..Default::default()
            },
            vb.pp("lstm"),
        )?;

        Ok(Self { forward, backward })
    }

    fn reverse_time_axis(xs: &Tensor) -> candle_core::Result<Tensor> {
        let seq_len = xs.dim(1)?;
        let mut steps = Vec::with_capacity(seq_len);
        for idx in (0..seq_len).rev() {
            steps.push(xs.i((.., idx, ..))?.contiguous()?);
        }

        let refs = steps.iter().collect::<Vec<_>>();
        Tensor::stack(&refs, 1)
    }

    pub(super) fn forward(&self, xs: &Tensor) -> candle_core::Result<Tensor> {
        let xs = xs.unsqueeze(0)?;

        let forward_states = self.forward.seq(&xs)?;
        let forward_hidden = forward_states
            .into_iter()
            .map(|state| state.h)
            .collect::<Vec<_>>();
        let forward_refs = forward_hidden.iter().collect::<Vec<_>>();
        let forward = Tensor::stack(&forward_refs, 1)?;

        let reversed_xs = Self::reverse_time_axis(&xs)?;
        let backward_states = self.backward.seq(&reversed_xs)?;
        let mut backward_hidden = backward_states
            .into_iter()
            .map(|state| state.h)
            .collect::<Vec<_>>();
        backward_hidden.reverse();
        let backward_refs = backward_hidden.iter().collect::<Vec<_>>();
        let backward = Tensor::stack(&backward_refs, 1)?;

        Tensor::cat(&[&forward, &backward], 2)?.squeeze(0)
    }
}

#[derive(Debug)]
pub(super) struct FeedForwardProjection {
    input: candle_nn::Linear,
    output: candle_nn::Linear,
}

impl FeedForwardProjection {
    pub(super) fn load(
        vb: VarBuilder,
        input_dim: usize,
        hidden_dim: usize,
        output_dim: usize,
    ) -> candle_core::Result<Self> {
        let input = candle_nn::linear(input_dim, hidden_dim, vb.pp("0"))?;
        let output = candle_nn::linear(hidden_dim, output_dim, vb.pp("3"))?;
        Ok(Self { input, output })
    }

    pub(super) fn forward(&self, xs: &Tensor) -> candle_core::Result<Tensor> {
        let hidden = self.input.forward(xs)?.relu()?;
        self.output.forward(&hidden)
    }
}

#[derive(Debug)]
pub(super) struct SpanRepresentationLayer {
    project_start: FeedForwardProjection,
    project_end: FeedForwardProjection,
    out_project: FeedForwardProjection,
}

impl SpanRepresentationLayer {
    pub(super) fn load(vb: VarBuilder, hidden_size: usize) -> candle_core::Result<Self> {
        let intermediate = gliner_ffn_hidden_size(hidden_size);
        let project_start = FeedForwardProjection::load(
            vb.pp("project_start"),
            hidden_size,
            intermediate,
            hidden_size,
        )?;
        let project_end = FeedForwardProjection::load(
            vb.pp("project_end"),
            hidden_size,
            intermediate,
            hidden_size,
        )?;
        let out_project = FeedForwardProjection::load(
            vb.pp("out_project"),
            hidden_size * 2,
            intermediate,
            hidden_size,
        )?;
        Ok(Self {
            project_start,
            project_end,
            out_project,
        })
    }

    pub(super) fn forward(
        &self,
        start_hidden: &Tensor,
        end_hidden: &Tensor,
    ) -> candle_core::Result<Tensor> {
        let start = self.project_start.forward(start_hidden)?;
        let end = self.project_end.forward(end_hidden)?;
        let combined = Tensor::cat(&[&start, &end], 1)?;
        self.out_project.forward(&combined)
    }
}
