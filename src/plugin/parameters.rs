use truce::prelude::{FloatParam, Params};

#[derive(Params)]
pub struct OrbitFmParams {
    #[param(
        name = "Master Volume",
        short_name = "Volume",
        range = "linear(0, 1)",
        default = 0.7,
        smooth = "exp(5)"
    )]
    pub master_volume: FloatParam,
}
