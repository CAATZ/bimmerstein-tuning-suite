// Use consistent precision across a scale. Distinct markers need distinct labels.
export function scaleLabels(values:number[],digits=5):string[]{
  const count=new Set(values).size;
  for(let n=digits;n<=15;n++){
    const labels=values.map(value=>String(Number(value.toPrecision(n))));
    if(new Set(labels).size===count){
      // Keep a guard digit on tightly zoomed scales (1000.25 would otherwise read 1000.3).
      return n===digits?labels:values.map(value=>String(Number(value.toPrecision(n+1))));
    }
  }
  return values.map(String);
}

export function stepDigits(step:number){
  return step>0 && step<1?Math.min(15,Math.ceil(-Math.log10(step))):0;
}

// Retain the definition's trailing zeros, hex and names. Expand a rounded
// decimal when the user needs to read or transfer the actual value.
export function preciseText(text:string,value:number){
  return /^[-+]?\d+(?:\.\d+)?(?:e[+-]?\d+)?$/i.test(text) && Number(text)!==value
    ? String(value) : text;
}

// Keep the table precision unless it would turn an actual change into a zero.
export function differenceLabel(value:number,digits:number) {
  const text=fixedEven(value,digits);
  return value!==0 && Number(text)===0?String(Number(value.toPrecision(5))):text;
}

export function fixedEven(value:number,digits:number) {
  let text=value.toFixed(digits);
  // Python rounds exact ties to even. Multiplying by 2^digits tests for a
  // binary midpoint without introducing a rounding error from 10^digits.
  const last=Number(text.at(-1));
  if(last%2 && Math.abs(value)*2**digits%1===0.5)text=text.slice(0,-1)+(last-1);
  return text;
}
