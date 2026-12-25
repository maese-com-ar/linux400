**free
dcl-s N int(5);
dou *on;
    N+=1;
    iter;
    N=99999;
enddo;
dow *off;
    N=99999;
enddo;
dow *on;
    if N=1;
        leave;
    else;
        return;
    endif;
enddo;
N+=1;
