import React from "react";
import {registerRoot} from "remotion";
import {Composition} from "remotion";
import {MotionBenchmark} from "./MotionBenchmark";
const Root=()=> <Composition id="MotionBenchmark" component={MotionBenchmark} durationInFrames={900} fps={30} width={1920} height={1080}/>;
registerRoot(Root);
