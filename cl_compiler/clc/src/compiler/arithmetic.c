/* Private generated-C exact arithmetic. Inputs/results never exceed1023 bytes. */
#define L400_ARITH_DIGITS 2048
struct l400_cl_number {
    unsigned char digits[L400_ARITH_DIGITS]; /* coefficient, least significant first */
    size_t length;
    unsigned int scale;
    int negative;
};
static inline int l400_cl_number_zero(const struct l400_cl_number *v) {
    return v->length==1 && v->digits[0]==0;
}
static inline void l400_cl_number_normalize(struct l400_cl_number *v) {
    while(v->length>1 && v->digits[v->length-1]==0) v->length--;
    if(l400_cl_number_zero(v)) {v->negative=0;v->scale=0;return;}
    size_t zeros=0;
    while(zeros+1<v->length && zeros<v->scale && v->digits[zeros]==0) zeros++;
    if(zeros) {memmove(v->digits,v->digits+zeros,v->length-zeros);v->length-=zeros;v->scale-=(unsigned int)zeros;}
}
static inline int l400_cl_number_pad(struct l400_cl_number *v,size_t zeros) {
    if(l400_cl_number_zero(v))return 1;
    if(zeros>L400_ARITH_DIGITS-v->length) return 0;
    memmove(v->digits+zeros,v->digits,v->length);memset(v->digits,0,zeros);v->length+=zeros;
    return 1;
}
static inline int l400_cl_number_parse(const char *text,struct l400_cl_number *out) {
    if(!text || strlen(text)>1023) return 0;
    struct l400_cl_decimal view;
    if(!l400_cl_parse_decimal(text,&view)) return 0;
    memset(out,0,sizeof(*out));out->length=1;
    if(view.first==view.digits) return 1;
    size_t end=view.digits;
    while(end>view.first+1 && l400_cl_at(&view,end-1)=='0') end--;
    out->length=end-view.first;out->negative=view.negative;
    long long scale=(long long)out->length-view.position;
    long long integer=scale<0?(long long)out->length-scale:(long long)out->length;
    long long bytes=scale>=(long long)out->length?scale+2:integer+(scale>0?1:0);
    bytes+=out->negative;
    if(bytes>1023) return 0; /* bound before expanding exponents */
    for(size_t i=0;i<out->length;i++) out->digits[i]=(unsigned char)(l400_cl_at(&view,end-i-1)-'0');
    if(scale<0) return l400_cl_number_pad(out,(size_t)-scale);
    out->scale=(unsigned int)scale;
    return 1;
}
static inline int l400_cl_number_format(char *out,size_t capacity,const struct l400_cl_number *value) {
    size_t count=value->length;
    if(value->scale>=count) count=(size_t)value->scale+1;
    count+=(value->scale!=0)+(value->negative!=0);
    if(!out || count>=capacity || count>1023) return 0;
    size_t cursor=0;
    if(value->negative)out[cursor++]='-';
    if(value->scale>=value->length) {
        out[cursor++]='0';out[cursor++]='.';
        for(size_t i=value->length;i<value->scale;i++)out[cursor++]='0';
    }
    for(size_t i=value->length;i>0;i--) {
        out[cursor++]=(char)('0'+value->digits[i-1]);
        if(i>1 && i-1==value->scale) out[cursor++]='.';
    }
    out[cursor]=0;
    return 1;
}
static inline int l400_cl_number_compare(const struct l400_cl_number *a,const struct l400_cl_number *b) {
    if(a->length!=b->length) return a->length>b->length?1:-1;
    for(size_t i=a->length;i>0;i--)
        if(a->digits[i-1]!=b->digits[i-1])return a->digits[i-1]>b->digits[i-1]?1:-1;
    return 0;
}
/* Magnitudes are aligned; caller proves a>=b. */
static inline void l400_cl_number_subtract(struct l400_cl_number *a,const struct l400_cl_number *b) {
    int borrow=0;
    for(size_t i=0;i<a->length;i++) {
        int digit=(int)a->digits[i]-(i<b->length?(int)b->digits[i]:0)-borrow;
        borrow=digit<0;a->digits[i]=(unsigned char)(digit+(borrow?10:0));
    }
    while(a->length>1 && a->digits[a->length-1]==0)a->length--;
}
static inline int l400_cl_number_add(struct l400_cl_number *a,struct l400_cl_number *b,struct l400_cl_number *out) {
    unsigned int scale=a->scale>b->scale?a->scale:b->scale;
    if(!l400_cl_number_pad(a,scale-a->scale) || !l400_cl_number_pad(b,scale-b->scale))return 0;
    a->scale=b->scale=scale;
    memset(out,0,sizeof(*out));out->scale=scale;
    if(a->negative!=b->negative) {
        int order=l400_cl_number_compare(a,b);
        *out=order>=0?*a:*b;
        l400_cl_number_subtract(out,order>=0?b:a);
    } else {
        out->length=a->length>b->length?a->length:b->length;out->negative=a->negative;
        unsigned int carry=0;
        for(size_t i=0;i<out->length;i++) {
            unsigned int digit=(i<a->length?a->digits[i]:0)+(i<b->length?b->digits[i]:0)+carry;
            out->digits[i]=(unsigned char)(digit%10);carry=digit/10;
        }
        if(carry) {if(out->length==L400_ARITH_DIGITS)return 0;out->digits[out->length++]=(unsigned char)carry;}
    }
    l400_cl_number_normalize(out);
    return 1;
}
static inline int l400_cl_number_multiply(const struct l400_cl_number *a,const struct l400_cl_number *b,struct l400_cl_number *out) {
    memset(out,0,sizeof(*out));out->length=a->length+b->length;
    if(out->length>L400_ARITH_DIGITS)return 0;
    out->negative=a->negative!=b->negative;out->scale=a->scale+b->scale;
    for(size_t i=0;i<a->length;i++) {
        unsigned int carry=0;
        for(size_t j=0;j<b->length;j++) {
            unsigned int digit=out->digits[i+j]+a->digits[i]*b->digits[j]+carry;
            out->digits[i+j]=(unsigned char)(digit%10);carry=digit/10;
        }
        size_t next=i+b->length;
        while(carry) {
            if(next==L400_ARITH_DIGITS)return 0;
            unsigned int digit=out->digits[next]+carry;
            out->digits[next++]=(unsigned char)(digit%10);carry=digit/10;
        }
    }
    l400_cl_number_normalize(out);
    return 1;
}
static inline int l400_cl_number_next(struct l400_cl_number *remainder,unsigned char digit,const struct l400_cl_number *denominator,unsigned char *quotient) {
    if(!l400_cl_number_zero(remainder) && !l400_cl_number_pad(remainder,1)) return 0;
    remainder->digits[0]=digit;
    while(remainder->length>1 && remainder->digits[remainder->length-1]==0)remainder->length--;
    *quotient=0;
    while(l400_cl_number_compare(remainder,denominator)>=0) {
        l400_cl_number_subtract(remainder,denominator);(*quotient)++;
        if(*quotient>9)return 0;
    }
    return 1;
}
static inline int l400_cl_number_divide(struct l400_cl_number *a,struct l400_cl_number *b,struct l400_cl_number *out) {
    if(l400_cl_number_zero(b))return 0;
    unsigned int scale=a->scale>b->scale?a->scale:b->scale;
    if(!l400_cl_number_pad(a,scale-a->scale) || !l400_cl_number_pad(b,scale-b->scale))return 0;
    a->scale=b->scale=0;
    /* Padding may give zero a noncanonical magnitude. */
    while(a->length>1 && a->digits[a->length-1]==0)a->length--;
    while(b->length>1 && b->digits[b->length-1]==0)b->length--;
    unsigned char most_significant[L400_ARITH_DIGITS];size_t count=0;
    struct l400_cl_number remainder;memset(&remainder,0,sizeof(remainder));remainder.length=1;
    for(size_t i=a->length;i>0;i--) {
        unsigned char digit;
        if(!l400_cl_number_next(&remainder,a->digits[i-1],b,&digit))return 0;
        if(digit || count) {if(count>=1023)return 0;most_significant[count++]=digit;}
    }
    if(!count)most_significant[count++]=0;
    unsigned int fractional=0;
    while(!l400_cl_number_zero(&remainder)) {
        if(count>=1023)return 0; /* bounded exact division; no rounded/truncated result */
        unsigned char digit;
        if(!l400_cl_number_next(&remainder,0,b,&digit))return 0;
        most_significant[count++]=digit;fractional++;
    }
    memset(out,0,sizeof(*out));out->length=count;out->scale=fractional;out->negative=a->negative!=b->negative;
    for(size_t i=0;i<count;i++)out->digits[i]=most_significant[count-i-1];
    l400_cl_number_normalize(out);
    return 1;
}
static inline int l400_cl_arithmetic_value(char *out,size_t capacity,const char *text) {
    struct l400_cl_number value;
    if(!l400_cl_number_parse(text,&value) || !l400_cl_number_format(out,capacity,&value)) {
        l400_set_status_cpf("CPF0006");return 0;
    }
    return 1;
}
static inline int l400_cl_arithmetic(char *out,size_t capacity,const char *left,const char *right,char operation) {
    struct l400_cl_number a,b,value;int valid=0;
    if(l400_cl_number_parse(left,&a) && l400_cl_number_parse(right,&b)) {
        if(operation=='-') {if(!l400_cl_number_zero(&b))b.negative=!b.negative;operation='+';}
        if(operation=='+') valid=l400_cl_number_add(&a,&b,&value);
        else if(operation=='*')valid=l400_cl_number_multiply(&a,&b,&value);
        else if(operation=='/')valid=l400_cl_number_divide(&a,&b,&value);
    }
    if(!valid || !l400_cl_number_format(out,capacity,&value)) {
        l400_set_status_cpf("CPF0006");return 0;
    }
    return 1;
}
